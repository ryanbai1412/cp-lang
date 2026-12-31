//! What a call's result takes from its arguments, and what a copied fn borrows: the captures
//! of its closures, not the place it was copied from (decision 784, R05.10.4).

use super::{modes, root, Keep, Src, Srcs, Var};
use cpl_ir::ir::{Arg, Expr, Mode, Place, Target, EK};
use cpl_ty::ty::Ty;

impl Keep<'_> {
    /// What a closure's lent capture of `p` borrows: the captured variable itself, which the
    /// closure uses in place and so can't outlive (decision 768), and what that variable holds.
    pub(super) fn capture(&self, p: &Place<Ty>) -> Srcs {
        let mut srcs = captured(self.view(p));
        match root(self.b, p) {
            Some(v @ Var::Local(l)) if !self.temp(l) && self.param(l).is_none() => {
                srcs.insert(Src::Caps(v));
            }
            Some(v @ Var::Global(_)) if self.main => {
                srcs.insert(Src::Caps(v));
            }
            Some(Var::Local(_) | Var::Global(_)) | None => {}
        }
        srcs
    }
    /// What the result of a call with no `lends` borrows: what its `var` arguments take, and
    /// what the fns among the others capture when the result can hold a fn.
    pub(super) fn called(&self, t: &Target<Ty>, args: &[Arg<Ty>], ty: &Ty) -> Srcs {
        let ms = modes(self.b, t);
        let mut srcs = self.moved_in(&ms, args);
        if self.b.has_fn(ty, 0) {
            srcs.extend(self.fn_caps(&ms, args));
        }
        srcs
    }
    pub(super) fn moved(&self, x: &Expr<Ty>) -> Srcs {
        if let EK::Pass(p, ..) | EK::Copy(p) | EK::Move(p) = &x.kind {
            if self.lent_root(p) {
                return self.view(p);
            }
        }
        self.given(x)
    }
    /// What the `var` arguments of a call borrow, which its result may hold (R05.7.2).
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
    /// What the fns among the lent `args` capture, which a result that can hold a fn may hold
    /// (R05.10.14): what each argument holds, a parameter's own captures standing for it. What
    /// an owning parameter takes is `moved_in`'s.
    fn fn_caps(&self, ms: &[Mode], args: &[Arg<Ty>]) -> Srcs {
        let caps = |srcs: Srcs| {
            (srcs.into_iter()).map(|s| match s {
                Src::Caller(l) | Src::Local(l) => Src::Caps(Var::Local(l)),
                Src::Global(g) => Src::Caps(Var::Global(g)),
                Src::Temp | Src::Static | Src::Caps(_) => s,
            })
        };
        (args.iter().zip(ms))
            .filter(|(_, m)| **m != Mode::Own)
            .flat_map(|(a, _)| match a {
                Arg::View(p) | Arg::Lend(p) => caps(self.held(p)).collect::<Vec<_>>(),
                Arg::Value(x) if self.b.has_fn(&x.ty, 0) => caps(self.value(x)).collect(),
                Arg::Value(_) => vec![],
            })
            .filter(|s| *s != Src::Static)
            .collect()
    }
    /// What a call of a closure lends from its captures: the captured variables themselves, so
    /// the result keeps them from changing while it is used (R05.10.18).
    pub(super) fn uncaptured(&self, srcs: Srcs) -> Srcs {
        (srcs.into_iter())
            .map(|s| match s {
                Src::Caps(Var::Local(l)) if self.param(l).is_none() => Src::Local(l),
                Src::Caps(Var::Global(g)) => Src::Global(g),
                Src::Caller(_)
                | Src::Local(_)
                | Src::Global(_)
                | Src::Temp
                | Src::Static
                | Src::Caps(_) => s,
            })
            .collect()
    }
    /// The parameter local a place starts at, when it starts at one.
    pub(super) fn param_of(&self, p: &Place<Ty>) -> Option<usize> {
        match root(self.b, p) {
            Some(Var::Local(l)) if self.param(l).is_some() => Some(l),
            Some(Var::Local(_) | Var::Global(_)) | None => None,
        }
    }
}

pub(super) fn makes_closure(e: &Expr<Ty>) -> bool {
    match &e.kind {
        EK::WalkBuild { each, .. } => makes_closure(each),
        EK::MakeClosure(_) => true,
        EK::MakeStruct(xs) => xs.iter().any(makes_closure),
        EK::Inject(x) | EK::Widen(x) | EK::MakeUnion(_, x) => makes_closure(x),
        EK::Int(_)
        | EK::TypeValue(_)
        | EK::F64(_)
        | EK::Bool(_)
        | EK::Kept(..)
        | EK::Unit
        | EK::Text(_)
        | EK::DomLen(_)
        | EK::DomLo(_)
        | EK::DomHeld(_)
        | EK::DomCounted(_)
        | EK::HasBound(..)
        | EK::Tag(_)
        | EK::Copy(_)
        | EK::Move(_)
        | EK::Pass(..)
        | EK::AddrOf(_)
        | EK::Lent(_)
        | EK::Call(..)
        | EK::Intr(..)
        | EK::CallValue(..) => false,
    }
}

/// What a closure's lent capture borrows: a local or global it captures stays its owner's to
/// write between the closure's uses; a caller's lend stays a lend of the caller's.
pub(super) fn captured(srcs: Srcs) -> Srcs {
    (srcs.into_iter())
        .map(|s| match s {
            Src::Local(l) => Src::Caps(Var::Local(l)),
            Src::Global(g) => Src::Caps(Var::Global(g)),
            Src::Caller(_) | Src::Temp | Src::Static | Src::Caps(_) => s,
        })
        .collect()
}
