//! What a binding holds besides its value's own storage: the lent value it re-lends
//! (R05.3.6, R05.3.8) and the fields of a lent binding a struct is built from (R05.4.4).
use super::Walk;
use crate::shape::Stage;
use crate::{Pl, Root};
use cpl_diag::codes;
use cpl_next_base::msg::Msg;
use cpl_next_ir::ir::{Expr, Place, EK};

impl<T: Stage> Walk<'_, T> {
    /// Whether `e` reads a lent binding whole: binding it re-lends it and owns nothing (R05.3.6).
    pub(super) fn relends(&self, e: &Expr<T>) -> bool {
        let EK::Copy(Place::Local(x)) = &e.kind else {
            return false;
        };
        let r = Root::Local(*x);
        !self.p.plain(&e.ty) && (self.borrowed.contains(&r) || self.b.relent.contains(&r))
    }
    /// `root` now holds what it was last given: a re-lend when `relends` (R05.3.8).
    pub(super) fn rebind(&mut self, root: Root, relends: bool) {
        if relends {
            self.b.relent.insert(root);
        } else {
            self.b.relent.remove(&root);
        }
    }
    /// R05.3.8: a binding that re-lends a value owns nothing to write through.
    pub(super) fn writes_relent(&mut self, site: u32, p: &Pl) {
        if self.b.relent.contains(&p.root) {
            let n = self.root_name(p.root);
            let msg = format!(
                "{n} holds a lent value and owns nothing, so it cannot be written through; \
                 bind a `.clone()` to own a copy"
            );
            self.err(site, Msg::verdict(codes::MUT_OF_IMMUTABLE, msg));
        }
    }
    /// A struct built into `root` from fields of a lent binding borrows them (R05.4.4).
    pub(super) fn note_built(&mut self, root: Root, xs: &[Expr<T>]) {
        let lent: Vec<(Pl, u32)> = (xs.iter())
            .filter_map(|x| {
                let EK::Copy(p @ Place::Field(..)) = &x.kind else {
                    return None;
                };
                let lent_field = fields_only(p) && !self.p.plain(&x.ty) && !self.generic_field(p);
                let q = self.pl(p).filter(|_| lent_field)?;
                self.borrowed.contains(&q.root).then_some((q, x.site))
            })
            .collect();
        if !lent.is_empty() {
            self.b.built.insert(root, lent);
        }
    }
}

/// Whether `p` is a binding or a path of fields from one.
pub(super) fn fields_only<T: Stage>(p: &Place<T>) -> bool {
    match p {
        Place::Local(_) | Place::Global(_) | Place::Named(_) => true,
        Place::Field(b, _) => fields_only(b),
        Place::Variant(..) | Place::Deref(_) | Place::Slot(..) | Place::Through(_) => false,
    }
}
