//! Closure captures: which are lent, held by reference, or moved in (R05.10.1, decision 759).

use super::*;

impl Lw<'_> {
    /// Per capture of the lambda a closure of type `t` makes, whether its body writes it.
    pub(super) fn written_caps(&self, t: &Ty) -> Vec<bool> {
        let Ty::Clo(c) = t else { return Vec::new() };
        let CloRef::Lambda(id, ..) = **c else {
            return Vec::new();
        };
        let Some(f) = self.funcs.get(&FuncKey::Lambda(id)) else {
            return Vec::new();
        };
        (f.params[..f.n_captures].iter())
            .map(|(c, _)| cpl_next_ir::ir::writes(&f.body, *c) || self.passed_written(&f.body, *c))
            .collect()
    }
    /// Whether a closure made in `b` captures local `l` and writes that capture: the outer
    /// closure's capture is written through it.
    fn passed_written(&self, b: &[Stmt<Ty>], l: usize) -> bool {
        let hit = |e: &Expr<Ty>| {
            let EK::MakeClosure(xs) = &e.kind else {
                return false;
            };
            let of_l = |x: &Expr<Ty>| matches!(&x.kind, EK::Copy(p) | EK::AddrOf(p) | EK::Lent(p) if p.local() == Some(l));
            (xs.iter().zip(self.written_caps(&e.ty))).any(|(x, w)| w && of_l(x))
        };
        crate::escape::site_of(b, &hit).is_some()
    }
    /// A capture keeps the marks of the place it reads, or points at. One that points at a
    /// binding nothing can reassign is lent: the closure only reads it (R05.10.1).
    pub(super) fn capture(&mut self, fr: &mut Fr, x: &mut Expr<Ty>, written: bool) {
        // A binding whose address the closure holds is lent where nothing can reassign it, else
        // held by reference (R05.10.1); an address a capture already holds is copied as it is.
        if let EK::AddrOf(p) = &x.kind {
            let var = match p {
                Place::Local(l) => fr.vars.get(*l).copied(),
                Place::Global(g) => self.mutable.get(*g).copied(),
                Place::Named(_)
                | Place::Field(..)
                | Place::Variant(..)
                | Place::Deref(_)
                | Place::Slot(..)
                | Place::Through(_) => None,
            };
            let t = Box::new(x.ty.clone());
            // Last used here, a binding the closure only reads moves in instead (decision 759).
            let moves = matches!(p, Place::Local(l) if fr.last.here.contains(l)
                && !fr.params.contains(l)
                && !fr.captured.contains(l)
                && !matches!(fr.locals.get(*l), Some(Ty::Lent(_) | Ty::Ref(_))));
            if moves && (var == Some(false) || var == Some(true) && !written) {
                x.kind = EK::Copy(p.clone());
                return self.expr(fr, x);
            }
            if let Place::Local(l) = p {
                fr.captured.insert(*l);
            }
            if var == Some(false) {
                x.ty = Ty::Lent(t);
                x.kind = EK::Lent(p.clone());
            } else {
                x.ty = Ty::Ref(t);
            }
        } else if let EK::Copy(Place::Local(l)) = &x.kind {
            if let Some(t @ (Ty::Ref(_) | Ty::Lent(_))) = fr.locals.get(*l) {
                x.ty = t.clone();
                return;
            }
        }
        let (EK::AddrOf(p) | EK::Lent(p), Ty::Ref(t) | Ty::Lent(t)) = (&x.kind, &mut x.ty) else {
            return self.expr(fr, x);
        };
        if let Some(u) = self.place_ty(fr, p) {
            **t = mark_lent(t, &u);
        }
    }
    /// The lambda `id`, made here: its captures take the marks of what they hold, and the
    /// parameters of the fn around it its result holds stay held in it.
    pub(super) fn lambda(&mut self, fr: &Fr, id: LambdaId, xs: &[Expr<Ty>]) {
        let k = FuncKey::Lambda(id);
        if self.done.contains(&id) {
            return;
        }
        let Some(f) = self.funcs.get_mut(&k) else {
            return;
        };
        let mut held = Vec::new();
        let mut lent = Vec::new();
        let mut owned = Vec::new();
        for (x, (c, _)) in xs.iter().zip(&f.params[..f.n_captures]) {
            if let Some(t) = f.locals.get_mut(*c) {
                if let Ty::Lent(_) = x.ty {
                    *t = x.ty.clone();
                    lent.push(*c);
                } else if let Ty::Ref(_) = x.ty {
                    *t = x.ty.clone();
                } else if matches!(x.kind, EK::Copy(Place::Local(_))) {
                    *t = mark_lent(t, &x.ty);
                    owned.push(*c);
                } else {
                    *t = mark_lent(t, &x.ty);
                }
            }
            if let EK::Copy(Place::Local(l)) | EK::Lent(Place::Local(l)) = x.kind {
                if fr.held.contains(&l) {
                    held.push(*c);
                }
            }
        }
        // The body reads a lent capture where it points, not through a reference.
        if !lent.is_empty() {
            visit_places(&mut f.body, &mut |p| through(p, &lent));
        }
        // A capture moved in is the closure's own value: the body reads it where it is.
        if !owned.is_empty() {
            visit_places(&mut f.body, &mut |p| direct(p, &owned));
        }
        self.func(&k, held);
    }
}
