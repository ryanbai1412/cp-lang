//! What a binding holds besides its value's own storage: the lent value it re-lends
//! (R05.3.6, R05.3.8) and the fields of a lent binding a struct is built from (R05.4.4).
use super::Walk;
use crate::shape::Stage;
use crate::{Pl, Root};
use cpl_ir::ir::{Expr, Place, EK};

impl<T: Stage> Walk<'_, T> {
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
