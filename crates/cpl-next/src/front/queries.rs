//! The declarations layer's queries: what a check, lowering or link reads of a scope's
//! declarations, each keyed by the scope it is of.
use crate::front::{self as modules, StdDecls};
use cpl_next_base::ids::FileId;
use cpl_next_base::log::Topic;
use cpl_next_db::db::{Computing, Db, DbError, Query, Shared};
use cpl_next_decls::decls::{self, Decls};
use std::sync::Arc;

/// The declarations an answer is checked over: the program at a root and the std it loads,
/// or std alone, as a std group's own check reads it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Scope {
    Program(FileId),
    Std,
}

/// `decls(root)`: the declarations of the program at `root` and of the std it loads. Its
/// answer holds ids and spans relative to their items, so an edit inside a body leaves it equal
/// and a signature edit changes it.
pub struct Declared;
impl Query for Declared {
    type Key = FileId;
    type Value = Shared<Decls>;
    const NAME: &'static str = "decls";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, root: &FileId) -> Result<Shared<Decls>, DbError> {
        let std = db.get::<StdDecls>(&())?;
        let l = crate::front::load(db, root);
        let d = decls::collect(&std.0, &l.modules, &l.seen, &l.prelude);
        Ok(Shared(Arc::new(d)))
    }
}

/// `std_decls()`: the declarations of std alone, every module loaded.
pub struct StdDeclared;
impl Query for StdDeclared {
    type Key = ();
    type Value = Shared<Decls>;
    const NAME: &'static str = "std_declared";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (): &()) -> Result<Shared<Decls>, DbError> {
        let std = db.get::<StdDecls>(&())?;
        let l = crate::front::load_std(db);
        let d = decls::collect(&std.0, &l.modules, &l.seen, &l.prelude);
        Ok(Shared(Arc::new(d)))
    }
}

/// The declarations of `scope`: the program at its root with std, or std alone.
pub fn declared(db: &Db, scope: &Scope) -> Result<Arc<Decls>, DbError> {
    Ok(match scope {
        Scope::Program(root) => db.get::<Declared>(root)?.0,
        Scope::Std => db.get::<StdDeclared>(&())?.0,
    })
}

/// The modules `scope` loads, for the lines and bodies a check reads.
pub fn loaded(db: &Db, scope: &Scope) -> modules::Loaded {
    match scope {
        Scope::Program(root) => crate::front::load(db, root),
        Scope::Std => crate::front::load_std(db),
    }
}
