//! How an item's signature is built over the other items' answers, read by key, without
//! writing the scope's tables (items.md 7(n)).
use super::Decls;
use crate::sym::{Added, SymLookup};
use crate::views::Items;

/// What a builder reads of the scope: the other items' rows by key and the names interned so
/// far. Collect gives its tables; the driver, each read a query.
#[derive(Clone, Copy)]
pub(super) struct SigCx<'a> {
    pub items: &'a dyn Items,
    pub syms: &'a dyn SymLookup,
}

impl Decls {
    pub(super) fn cx(&self) -> SigCx<'_> {
        SigCx {
            items: self,
            syms: &self.syms,
        }
    }
    /// Runs builder step `f` over these tables read-only, joining the names it interns into
    /// them after (items.md 7(n)).
    pub(super) fn with_added<R>(&mut self, f: impl FnOnce(SigCx, &mut Added) -> R) -> R {
        let mut added = Added::over(&self.syms);
        let r = f(self.cx(), &mut added);
        let new = added.into_added();
        self.syms.join(&new);
        r
    }
}
