//! What a value borrows through the fns it holds and the values it was given (R05.10.14).
use super::{root, Keep, Src, Srcs, Var};
use crate::check::modes;
use cpl_ir::ir::{Arg, Expr, Mode, Place, Target, EK};
use cpl_ty::ty::Ty;
use std::collections::BTreeSet;

impl Keep<'_> {
    /// What a call `e` whose result can hold a fn borrows through the fns its arguments hold:
    /// what those fns capture (R05.10.14). A holder uses them at each use, as if calling them,
    /// so they bound how long the result lives, not when the captures may change.
    pub(super) fn fn_caps(&self, e: &Expr<Ty>) -> Srcs {
        if let EK::MakeStruct(xs) = &e.kind {
            return (xs.iter())
                .filter(|x| matches!(x.ty, Ty::Fn(..) | Ty::Clo(_)))
                .flat_map(|x| self.value(x))
                .filter(|s| !matches!(s, Src::Static | Src::Caller(_)))
                .collect();
        }
        let EK::Call(t @ (Target::Fn(_) | Target::Trait { .. }), args, _) = &e.kind else {
            return Srcs::new();
        };
        let plain_call =
            (self.decl(t)).is_some_and(|f| !self.b.d.generator(f) && !self.b.d.declares_lends(f));
        if !plain_call || !self.b.has_fn(&e.ty, 0) {
            return Srcs::new();
        }
        let moved = self.moved_in(&modes(self.b, t), args);
        (args.iter())
            .flat_map(|a| match a {
                Arg::Value(x) => self.value(x),
                Arg::View(p) | Arg::Lend(p) => self.held(p),
            })
            // A variable that holds fns itself lends what they capture: a view of a list of
            // closures borrows their captures, not the list.
            .flat_map(|s| match s {
                Src::Local(l) if self.f.locals.get(l).is_some_and(|t| self.b.has_fn(t, 0)) => {
                    self.from.get(&Var::Local(l)).cloned().unwrap_or_default()
                }
                Src::Local(_) | Src::Caller(_) | Src::Global(_) | Src::Temp | Src::Static => {
                    BTreeSet::from([s])
                }
            })
            // What a caller's value captures outlives the call.
            .filter(|s| !matches!(s, Src::Static | Src::Caller(_)) && !moved.contains(s))
            .collect()
    }
    pub(super) fn param_root(&self, p: &Place<Ty>) -> bool {
        matches!(root(self.b, p), Some(Var::Local(l)) if self.param(l).is_some())
    }
    pub(super) fn moved_in(&self, ms: &[Mode], args: &[Arg<Ty>]) -> Srcs {
        (args.iter().zip(ms))
            .filter(|(_, m)| **m == Mode::Own)
            .flat_map(|(a, _)| match a {
                Arg::Value(x) => self.moved(x),
                Arg::View(p) => self.view(p),
                Arg::Lend(_) => Srcs::new(),
            })
            .filter(|s| *s != Src::Static)
            .collect()
    }
}
