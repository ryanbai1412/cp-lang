//! The declarations layer's queries: what a check, lowering or link reads of a scope's
//! declarations, each keyed by the scope it is of.
use crate::front::{self as modules, StdDecls};
use cpl_base::ids::FileId;
use cpl_base::log::Topic;
use cpl_db::db::{Computing, Db, DbError, Query, Shared};
use cpl_items::decls::{self, Decls};
use std::sync::Arc;

/// The declarations an answer is checked over: the program at a root and the std it loads,
/// or std alone, as a std group's own check reads it.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum Scope {
    Program(FileId),
    Std,
}

impl Scope {
    /// The prepared declarations extended by this scope's own items.
    pub(crate) fn base(&self) -> Option<Self> {
        match self {
            Self::Std => None,
            Self::Program(_) => Some(Self::Std),
        }
    }

    /// Module positions are local to a load. Translate them before asking
    /// for a module answer, including when validating an older memo.
    pub(crate) fn module_map(&self, db: &Db) -> Result<cpl_items::modules::ModuleMap, DbError> {
        Ok(match self {
            Self::Std => {
                db.get::<modules::LibManifest>(&cpl_base::ids::LibId::Std)?
                    .module_map
            }
            Self::Program(root) => db.get::<LoadedModules>(root)?,
        })
    }

    /// A developer dump covers one program or std alone.
    pub(crate) fn for_root(root: Option<&FileId>) -> Self {
        root.cloned().map_or(Self::Std, Self::Program)
    }
}

/// The module closure and its order are independent of item bodies.
pub(super) struct LoadedModules;
impl Query for LoadedModules {
    type Key = FileId;
    type Value = cpl_items::modules::ModuleMap;
    const NAME: &'static str = "loaded_modules";
    const STAGE: Topic = Topic::Parse;

    fn compute(db: &Computing<Self>, root: &FileId) -> Result<Self::Value, DbError> {
        Ok(db.get::<modules::Loads>(root)?.0.module_map.clone())
    }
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
        // What `collect` reads of the load is all in `decl_inputs`, so a body edit that leaves
        // those equal makes no declarations.
        let inputs = db.get::<DeclInputsOf>(root)?.0;
        let l = match db.get_covered::<crate::front::Loads>(root) {
            Ok(crate::front::LoadedOnce(l)) => l,
            Err(_) => crate::front::load(db, root),
        };
        let d = inputs.collect(&std.0, &l.modules);
        Ok(Shared(Arc::new(d)))
    }
}

/// `decl_inputs(root)`: what `decls(root)` reads of the program's own modules, cut off by value.
pub struct DeclInputsOf;
impl Query for DeclInputsOf {
    type Key = FileId;
    type Value = Shared<decls::inputs::DeclInputs>;
    const NAME: &'static str = "decl_inputs";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, root: &FileId) -> Result<Self::Value, DbError> {
        let std = db.get::<StdDecls>(&())?;
        let l = crate::front::load(db, root);
        let reads = l
            .module_map
            .keys()
            .iter()
            .filter(|key| key.lib != cpl_base::ids::LibId::Std)
            .map(|key| db.get::<modules::ModuleForms>(key))
            .collect::<Result<Vec<_>, _>>()?;
        let d = decls::inputs::decl_inputs(&std.0, &l.modules, reads, &l.seen, &l.prelude);
        Ok(Shared(Arc::new(d)))
    }
}

/// The table view of std's prepared declarations for the remaining
/// whole-table readers. A library has no program layer.
pub struct StdDeclared;
impl Query for StdDeclared {
    type Key = ();
    type Value = Shared<Decls>;
    const NAME: &'static str = "std_declared";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (): &()) -> Result<Shared<Decls>, DbError> {
        let std = db.get::<StdDecls>(&())?;
        Ok(Shared(Arc::new(std.0.d.clone())))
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
pub fn loaded(db: &Db, scope: &Scope) -> Arc<modules::Loaded> {
    match scope {
        Scope::Program(root) => crate::front::load(db, root),
        Scope::Std => Arc::new(crate::front::load_std(db)),
    }
}
