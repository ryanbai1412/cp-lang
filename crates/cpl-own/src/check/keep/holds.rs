//! What a binding holds: a lent value, which owns nothing to write through, or its own (R05.3).
use super::{root, Keep, Src, Srcs, Var};
use cpl_diag::codes;
use cpl_ir::ir::{Expr, Mode, Place, Target, EK};
use cpl_ty::ty::Ty;
use std::collections::BTreeSet;

impl Keep<'_> {
    /// Whether `p` is reached through a parameter the caller lends rather than gives.
    pub(super) fn lent_root(&self, p: &Place<Ty>) -> bool {
        matches!(root(self.b, p), Some(Var::Local(t)) if self.param(t).is_some()
            && !self.f.params.iter().any(|&(l, m)| l == t && m == Mode::Own))
    }
    /// Whether an owned `pass p` is a copy: `p` is a cell or the checker's temporary, not a
    /// binding passed on whole, and no read lend's no-silent-copy rule applies (R05.3.5).
    pub(super) fn copy_of(&self, p: &Place<Ty>) -> bool {
        let binding = match p {
            Place::Local(l) => !self.temp(*l),
            Place::Global(_) | Place::Named(_) => true,
            Place::Field(..)
            | Place::Walked(..)
            | Place::Variant(..)
            | Place::Deref(_)
            | Place::Slot(..)
            | Place::Through(_) => false,
        };
        !binding && (self.mut_root(p) || !self.lent_root(p))
    }
    /// What a copy of `p` borrows: what the places it views hold, not those places (R01.6.4).
    pub(super) fn copied(&self, p: &Place<Ty>) -> Srcs {
        let of = |v: Var| self.from.get(&v).cloned().unwrap_or_default();
        (self.held(p).into_iter())
            .flat_map(|s| match s {
                Src::Local(l) => of(Var::Local(l)),
                Src::Global(g) => of(Var::Global(g)),
                Src::Temp => Srcs::new(),
                Src::Caller(_) | Src::Static | Src::Caps(_) => BTreeSet::from([s]),
            })
            .collect()
    }
    /// Whether `p` is reached through a `mut` parameter.
    pub(super) fn mut_root(&self, p: &Place<Ty>) -> bool {
        matches!(root(self.b, p), Some(Var::Local(t))
            if self.f.params.iter().any(|&(l, m)| l == t && m == Mode::Mut))
    }
    /// `v` now holds `e`: a lent value when `e` reads a lent value or a heap place (R05.3.6).
    pub(super) fn rebind(&mut self, v: Var, e: &Expr<Ty>) {
        if !self.b.plain(&e.ty) && self.lends_value(e) {
            self.relent.insert(v);
        } else {
            self.relent.remove(&v);
        }
    }
    fn lends_value(&self, e: &Expr<Ty>) -> bool {
        if let EK::Copy(p) | EK::Pass(p, ..) = &e.kind {
            return self.lent_place(p);
        }
        // A lent view borrows its storage. Other results may own storage
        // that contains lent elements, and can still write to it.
        // Reassignment is allowed, but binding the result to a var does not
        // turn a read lend into permission to mutate the backing storage.
        matches!(&e.kind, EK::Call(Target::Fn(f), ..)
            if self.b.d.reads_key(f.decl) || (self.b.d.declares_lends(f.decl)
                && matches!(e.ty, Ty::Struct(s, ..) if self.b.d.index_view(s))))
    }
    /// Whether reading `p` reads a lent value: a lent binding, a parameter the caller lends,
    /// top-level state from a fn (R05.11.1), or a part of a binding.
    pub(super) fn lent_place(&self, p: &Place<Ty>) -> bool {
        let Some(v) = root(self.b, p) else {
            return false;
        };
        if self.relent.contains(&v) {
            return true;
        }
        let temp = self.temp_var(v);
        match p {
            Place::Local(_) => !temp && self.lent_root(p) && !self.mut_root(p),
            Place::Global(_) | Place::Named(_) => !self.main,
            // A part of a temporary moves out of it, as destructuring does.
            Place::Field(..)
            | Place::Walked(..)
            | Place::Variant(..)
            | Place::Slot(..)
            | Place::Deref(_)
            | Place::Through(_) => !temp,
        }
    }
    /// A write through `v`: wrong while it holds a lent value, as it owns nothing (R05.3.8). A
    /// temporary the compiler binds to a cell is that cell, so a write through it writes there.
    pub(super) fn through(&mut self, v: Var, site: u32) {
        let temp = self.temp_var(v);
        if !temp && self.relent.contains(&v) {
            let m = format!(
                "{} holds a lent value and owns nothing, so it can't be written through; bind a `.clone()` to own a copy",
                self.name(v)
            );
            self.err_as(codes::MUT_OF_IMMUTABLE, site, m);
        }
    }
}
