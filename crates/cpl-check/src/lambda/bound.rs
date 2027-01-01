//! Inferring a function type from the bounds on its parameter (R08.1.4).
use super::*;
use cpl_items::decls::{ImplIdx, TraitRef};

impl Infer<'_> {
    /// Prefer the written arity. Only let a unary impl constrain the solver when
    /// its argument really can be unpacked by the patterns (R06.1.4).
    pub(super) fn lambda_impl(&mut self, v: usize, arity: usize, unpack: bool) -> Ty {
        if let Some(f) = self.fn_impl_for(v, arity) {
            return f;
        }
        if unpack {
            let (candidate, trial) = self.trial(|cx| cx.fn_impl_for(v, 1));
            if let Some(Ty::Fn(ps, ret, set)) = candidate {
                if self.parts(&ps[0]).is_some() {
                    self.commit(trial);
                    return Ty::Fn(ps, ret, set);
                }
            }
            self.discard(trial);
        }
        Ty::Var(v)
    }

    /// The one impl, of a bound on `v`, for a fn type of `arity` parameters (R08.1.4).
    pub(crate) fn fn_impl(&self, v: usize, arity: usize) -> Option<(ImplIdx, TraitRef)> {
        let bounds: Vec<TraitRef> = (self.b.close.obligations.iter())
            .filter(|(t, ..)| self.shallow(t) == Ty::Var(v))
            .map(|(_, r, ..)| r.clone())
            .collect();
        // Any fn type of that arity: the impls that apply to it, headed ones first (R08.1.4).
        let impls = self.impls();
        let found: Vec<(ImplIdx, TraitRef)> = (bounds.iter())
            .flat_map(|r| {
                (impls.best_probe(decls::Probe::Fn(arity), r.tr).into_iter())
                    .filter(|k| !impls.imp(*k).blanket())
                    .map(move |k| (k, r.clone()))
            })
            .collect();
        let [(k, r)] = &found[..] else {
            return None;
        };
        Some((*k, r.clone()))
    }
    /// The fn type a lambda of `arity` parameters given for `v` is: the one impl of a trait
    /// bounding `v` that targets a fn type of that arity (`impl<T> Op<T> for (T, T) -> T`), its
    /// parameters fixed by the bound's arguments. `v` becomes that fn type, so the lambda passes
    /// as a value of it.
    pub(crate) fn fn_impl_for(&mut self, v: usize, arity: usize) -> Option<Ty> {
        let (k, r) = self.fn_impl(v, arity)?;
        let impls = self.impls();
        let im = impls.imp(k).clone();
        let Ty::Fn(ps, ret, _) = &im.for_ else {
            return None;
        };
        let at = self.b.solver.tys[v].origin.at.clone();
        let targs: Vec<Ty> = (0..im.generics.len())
            .map(|j| self.new_ty_at(VarKind::TypeArg(Generic::Impl(k), j), at.clone()))
            .collect();
        let sub = Subst {
            tys: &targs,
            sets: &[],
        };
        let f = Ty::Fn(
            ps.iter().map(|p| sub.ty(p)).collect(),
            Box::new(sub.ty(ret)),
            self.new_set(),
        );
        let args: Vec<Ty> = im.trait_.args.iter().map(|a| sub.ty(a)).collect();
        let fits = self.unify_all(args.iter().zip(&r.args)).is_ok();
        (fits && self.unify_or_clash(&Ty::Var(v), &f).is_ok()).then_some(f)
    }
}
