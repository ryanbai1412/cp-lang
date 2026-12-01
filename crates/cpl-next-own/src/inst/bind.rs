//! What a binding holds besides its value's own storage: the lent value it re-lends
//! (R05.3.6, R05.3.8) and the fields of a lent binding a struct is built from (R05.4.4).
use super::Walk;
use crate::shape::{Kind, Stage};
use crate::{Pl, Root};
use cpl_diag::codes;
use cpl_next_base::msg::Msg;
use cpl_next_ir::ir::{Expr, Place, EK};
use std::collections::BTreeSet;

impl<T: Stage> Walk<'_, T> {
    /// Whether binding `e` re-lends and owns nothing (R05.3.6, decision 757): `e` reads a heap
    /// place inside a named binding (an owned binding read whole moves instead), or a lent binding.
    pub(super) fn relends(&self, e: &Expr<T>) -> bool {
        let EK::Copy(p) = &e.kind else {
            return false;
        };
        if self.p.plain(&e.ty) {
            return false;
        }
        match p {
            Place::Local(x) => {
                let r = Root::Local(*x);
                self.borrowed.contains(&r) || self.b.relent.contains(&r)
            }
            // A part of a temporary the lowering made moves out of it, as destructuring does.
            Place::Field(..) | Place::Variant(..) | Place::Slot(..) => {
                self.pl(p).is_some_and(|q| {
                    !self.temp(q.root)
                        && !super::fresh(&self.b.made, &self.b.spilled, &self.b.lent, q.root)
                })
            }
            Place::Global(_) | Place::Named(_) | Place::Deref(_) | Place::Through(_) => false,
        }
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

impl<T: Stage> Walk<'_, T> {
    /// What reading place `p` as `e` holds: the lends of `p`'s binding, and `p` itself unless
    /// the read is a copy or a move out; `true` when it is a copy or move, whose set is final.
    pub(super) fn read_sources(&self, e: &Expr<T>, p: &Place<T>) -> (BTreeSet<Pl>, bool) {
        let mut out = BTreeSet::new();
        if let Some(q) = self.pl(p) {
            out.extend(self.b.lent.get(&q.root).into_iter().flatten().cloned());
            // A plain value read out is a copy: it holds only what its binding was given.
            // So is a field of a type parameter's type: each instance copies it (R05.2.2).
            // A fn value read out of a borrowed binding still holds what it borrows.
            let fn_value = matches!(self.p.kind(&e.ty), Kind::FnValue);
            let copy = matches!(e.kind, EK::Copy(_))
                && (self.p.plain(&e.ty) && !fn_value || self.generic_field(p));
            // A part read out of a binding that holds a lend views what it holds and
            // owns nothing of the binding (R05.3.6).
            let held = matches!(e.kind, EK::Copy(_))
                && self.b.holds.contains(&q.root)
                && !self.borrowed.contains(&q.root)
                && self.b.lent.get(&q.root).is_some_and(|h| !h.is_empty());
            // A part of an owned binding read at its last use moves out of it.
            let moved = matches!(e.kind, EK::Copy(_) | EK::Pass(..))
                && !q.path.is_empty()
                && self.b.decl.contains_key(&q.root)
                && !self.borrowed.contains(&q.root)
                && matches!(q.root, Root::Local(l) if self.last.here.contains(&l));
            if self.temp(q.root) || copy || held || moved {
                return (out, true);
            }
            if self.borrowed.contains(&q.root)
                || !q.path.is_empty()
                || !matches!(e.kind, EK::Copy(_))
            {
                out.insert(q);
            }
        }
        (out, false)
    }
}
