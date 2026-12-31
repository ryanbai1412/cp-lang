//! Each scope's answers (items.md 7a (j)): an item's signature and a module's answer under the
//! program at a root, or under std alone, each cut off by value so a read of one item's rows
//! stands through an edit to another's.
use super::queries::{declared, Scope};
use super::std_answers::{StdItemRows, StdLibAnswers, StdModuleAnswer, StdSignature};
use super::*;
use cpl_items::decls::{ItemRows, ModId, ModuleAnswer, RowOwners, Signature};

/// `item_rows(scope)`: which rows of `decls(scope)` each item declares.
pub(crate) struct ItemRowsOf;
impl Query for ItemRowsOf {
    type Key = Scope;
    type Value = Shared<ItemRows>;
    const NAME: &'static str = "item_rows";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Shared<ItemRows>, DbError> {
        if let Scope::Std = scope {
            return db.get::<StdItemRows>(&());
        }
        Ok(Shared(Arc::new(ItemRows::of(&*declared(db, scope)?))))
    }
}

/// `signature((scope, item))`: `item`'s rows, facts and diagnostics under `scope`. A std item's
/// differ by scope: the core gains impls for a program's record shapes.
pub(crate) struct SignatureOf;
impl Query for SignatureOf {
    type Key = (Scope, ItemId);
    type Value = Shared<Signature>;
    const NAME: &'static str = "signature";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, item): &Self::Key) -> Result<Self::Value, DbError> {
        if let Scope::Std = scope {
            return db.get::<StdSignature>(item);
        }
        let rows = db.get::<ItemRowsOf>(scope)?.0;
        Ok(Shared(Arc::new(
            rows.signature(&*declared(db, scope)?, item),
        )))
    }
}

/// `row_owners(scope)`: the item that declares each fn, struct and trait row under `scope`, read
/// from its items' signatures.
pub(crate) struct RowOwnersOf;
impl Query for RowOwnersOf {
    type Key = Scope;
    type Value = Shared<RowOwners>;
    const NAME: &'static str = "row_owners";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let items: Vec<ItemId> = match scope {
            Scope::Std => db.get::<StdLibAnswers>(&())?.0.items.clone(),
            Scope::Program(_) => db.get::<ItemRowsOf>(scope)?.0.items().cloned().collect(),
        };
        let sig = |i: &ItemId| {
            db.get::<SignatureOf>(&(scope.clone(), i.clone()))
                .map(|s| s.0)
        };
        let sigs = items.iter().map(sig).collect::<Result<Vec<_>, DbError>>()?;
        Ok(Shared(Arc::new(RowOwners::of(
            items.iter().zip(sigs.iter().map(|s| &**s)),
        ))))
    }
}

/// `module_answer((scope, m))`: module `m`'s names, exports, errors and statements under the
/// scope, or none when the scope has no module `m`.
pub(crate) struct ModuleAnswerOf;
impl Query for ModuleAnswerOf {
    /// The module by its number: `ModId` keys nothing.
    type Key = (Scope, usize);
    type Value = Shared<Option<ModuleAnswer>>;
    const NAME: &'static str = "module_answer";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, (scope, m): &Self::Key) -> Result<Self::Value, DbError> {
        // Std's own modules are its answers; the empty program module std alone is collected
        // with is not std's, and goes with that collect (I7).
        if let Scope::Std = scope {
            if *m < db.get::<StdLibAnswers>(&())?.0.modules {
                let a = ModuleAnswer::clone(&db.get::<StdModuleAnswer>(m)?.0);
                return Ok(Shared(Arc::new(Some(a))));
            }
        }
        let d = declared(db, scope)?;
        let a = (*m < d.views.len()).then(|| ModuleAnswer::of(&d, ModId(*m)));
        Ok(Shared(Arc::new(a)))
    }
}
