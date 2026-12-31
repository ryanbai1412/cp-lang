//! Each scope's answers (items.md 7a (j)): an item's signature and a module's answer under the
//! program at a root, or under std alone, each cut off by value so a read of one item's rows
//! stands through an edit to another's.
use super::queries::{declared, Scope};
use super::*;
use cpl_items::decls::{ItemRows, ModId, ModuleAnswer, Signature};

/// `item_rows(scope)`: which rows of `decls(scope)` each item declares.
pub(crate) struct ItemRowsOf;
impl Query for ItemRowsOf {
    type Key = Scope;
    type Value = Shared<ItemRows>;
    const NAME: &'static str = "item_rows";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Shared<ItemRows>, DbError> {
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
        let rows = db.get::<ItemRowsOf>(scope)?.0;
        Ok(Shared(Arc::new(
            rows.signature(&*declared(db, scope)?, item),
        )))
    }
}

/// `row_owners(scope)`: the item that declares each fn, struct and trait row of `decls(scope)`.
pub(crate) struct RowOwnersOf;
impl Query for RowOwnersOf {
    type Key = Scope;
    type Value = Shared<cpl_items::decls::RowOwners>;
    const NAME: &'static str = "row_owners";
    const STAGE: Topic = Topic::Decls;
    fn compute(db: &Computing<Self>, scope: &Scope) -> Result<Self::Value, DbError> {
        let d = declared(db, scope)?;
        Ok(Shared(Arc::new(cpl_items::decls::RowOwners::of(&d))))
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
        let d = declared(db, scope)?;
        let a = (*m < d.views.len()).then(|| ModuleAnswer::of(&d, ModId(*m)));
        Ok(Shared(Arc::new(a)))
    }
}
