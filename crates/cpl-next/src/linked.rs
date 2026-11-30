//! The build of one program (handbook/design/next/incremental.md, "Whole-program steps"):
//! `program(BuildKey)`, keyed by the root file and what changes the program built from it. Its
//! compute runs the whole pipeline (`compile`) until decls, check and lower answer per item;
//! the `cpl-next` crate move makes it read `generic(ItemId)` and link's per-item answers, and
//! `next_snapshot_keyed_queries` counts it until then.
use crate::facade::Program;
use crate::{compile, Diag};
use cpl_contract::FileId;
use cpl_next_db::db::{Db, DbError, Query};
use cpl_next_db::items::Source;
use cpl_next_decls::decls::{self, Decls};
pub use cpl_next_decls::modules::set_std;
use cpl_next_decls::modules::{self, StdDecls};
use cpl_next_ir::build::{Build, Checks, Entry, Judge};
use std::sync::Arc;

/// What a build is of: the root file, and each setting that changes the program built from it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct BuildKey {
    pub root: FileId,
    /// Its runs report the semantic events, for trace.
    pub events: bool,
    /// Every `@fast` fn runs its CP body, not its op.
    pub bodies: bool,
    pub judge: Option<Judge>,
    pub checks: Checks,
    /// Where the run starts, so a test's build and the program's never share a link.
    pub entry: Entry,
}

pub use cpl_next_db::db::Shared;

/// A value compared by what it holds, so an equal recompute leaves its readers' answers.
pub struct Same<T>(pub Arc<T>);

impl<T> Clone for Same<T> {
    fn clone(&self) -> Self {
        Same(self.0.clone())
    }
}

impl<T: PartialEq> PartialEq for Same<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0) || *self.0 == *other.0
    }
}

impl<T: PartialEq> Eq for Same<T> {}

/// `decls(root)`: the declarations of the program at `root` and of the std it loads. Its
/// answer holds ids and spans relative to their items, so an edit inside a body leaves it equal
/// and a signature edit changes it.
pub struct Declared;
impl Query for Declared {
    type Key = FileId;
    type Value = Same<Decls>;
    const NAME: &'static str = "decls";
    fn compute(db: &Db, root: &FileId) -> Result<Same<Decls>, DbError> {
        let std = db.get::<StdDecls>(&())?;
        let l = modules::load(db, root);
        let d = decls::collect(&std.0, &l.modules, &l.seen, &l.prelude);
        Ok(Same(Arc::new(d)))
    }
}

/// A built program, or every diagnostic that stops it, in layer order. Two builds are the
/// same answer only as the same allocation, so a rebuilt program counts as changed.
#[derive(Clone)]
pub struct Built(pub Result<Arc<Program>, Arc<[Diag]>>);

impl PartialEq for Built {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Ok(a), Ok(b)) => Arc::ptr_eq(a, b),
            (Err(a), Err(b)) => Arc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl Eq for Built {}

/// `program(BuildKey)`: the root file built, with the optimized fns its runs use.
pub struct Linked;
impl Query for Linked {
    type Key = BuildKey;
    type Value = Built;
    const NAME: &'static str = "program";
    fn compute(db: &Db, job: &BuildKey) -> Result<Built, DbError> {
        if db.input::<Source>(&job.root)?.is_none() {
            return Ok(Built(Err(Arc::from(Vec::new()))));
        }
        let built = compile(
            db,
            &job.root,
            job.events,
            &Build {
                judge: job.judge.clone(),
                checks: job.checks,
                entry: job.entry.clone(),
            },
        );
        Ok(Built(
            (built.map(|mut c| {
                if job.bodies {
                    c.without_fast();
                }
                Arc::new(Program(c))
            }))
            .map_err(Arc::from),
        ))
    }
}

/// `tops(root)`: each of the program's top-level values, the global it binds and its type, from
/// one check of the whole top level (a later statement can still fix a value's type).
pub struct Tops;
impl Query for Tops {
    type Key = FileId;
    type Value = Arc<[(cpl_next_ir::ty::TopValueId, usize, cpl_next_ir::ty::Ty)]>;
    const NAME: &'static str = "tops";
    fn compute(db: &Db, root: &FileId) -> Result<Self::Value, DbError> {
        let d = db.get::<Declared>(root)?.0;
        let loaded = modules::load(db, root);
        let values = crate::consts::Evaluator::new(&d, &loaded);
        let c = crate::checker(
            &d,
            &loaded,
            &values,
            Build::program(None, Checks::CHECKED),
            &[],
            &crate::check::Ids::default(),
            &d.statements,
        );
        Ok(c.finish_tops().into())
    }
}

/// `const_value(root, c)`: library const `c` checked alone, whichever body reads it
/// (structure.md change 1b).
pub struct ConstValue;
impl Query for ConstValue {
    type Key = (FileId, cpl_next_ir::ids::ItemNo);
    type Value = Option<Shared<crate::check::ConstAnswer>>;
    const NAME: &'static str = "const_value";
    fn compute(db: &Db, (root, c): &Self::Key) -> Result<Self::Value, DbError> {
        let d = db.get::<Declared>(root)?.0;
        let loaded = modules::load(db, root);
        let values = crate::consts::Evaluator::new(&d, &loaded);
        let build = Build::program(None, Checks::CHECKED);
        let ids = crate::check::Ids::default();
        let checker = crate::checker(&d, &loaded, &values, build, &[], &ids, &[]);
        Ok(checker.finish_const(*c).map(|a| Shared(Arc::new(a))))
    }
}

/// `global(root, id)`: the global the program's top-level value `id` binds and its type. A body
/// checked on its own reads a top-level value through this (structure.md change 1b), so its
/// answer does not depend on which bodies were checked before it.
pub struct Global;
impl Query for Global {
    type Key = (FileId, cpl_next_ir::ty::TopValueId);
    type Value = Option<(usize, cpl_next_ir::ty::Ty)>;
    const NAME: &'static str = "global";
    fn compute(db: &Db, (root, id): &Self::Key) -> Result<Self::Value, DbError> {
        let tops = db.get::<Tops>(root)?;
        Ok(tops.iter().find(|t| t.0 == *id).map(|t| (t.1, t.2.clone())))
    }
}
