//! How an item's signature is built over the other items' answers, read by key, without
//! writing the scope's tables (items.md 7(n)).
use super::Decls;

impl Decls {
    /// Runs builder step `f` over these tables read-only, joining the names it interns into
    /// them after (items.md 7(n)).
    pub(super) fn with_added<R>(
        &mut self,
        f: impl FnOnce(&Decls, &mut crate::sym::Added) -> R,
    ) -> R {
        let mut added = crate::sym::Added::over(&self.syms);
        let r = f(self, &mut added);
        let new = added.into_added();
        self.syms.join(&new);
        r
    }
}
