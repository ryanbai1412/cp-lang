//! Fn values whose results borrow (R05.10.18, decision 772). A call through `A -> lends R`, or
//! through a lambda whose body returns a lend, borrows the fn value's sources and the call's
//! read arguments. A lambda like that can't go where a fn type promises an owned result.
use super::{Keep, Src, Srcs};
use crate::check::conflicts::{uses_in, Use};
use crate::check::{root, Var};
use crate::generic::Bodies;
use cpl_ir::ir::{Arg, Expr, Stmt, Target, EK};
use cpl_ty::ty::{Member, SetTy, Ty};
use std::collections::BTreeSet;

impl Keep<'_> {
    /// Whether a call through a fn value of type `t` returns a lend.
    pub(super) fn lends_fn(&self, t: &Ty) -> bool {
        match t {
            Ty::Fn(_, r, s) => matches!(**r, Ty::Lends(_)) || self.set_lends(s),
            Ty::Mut(t) => self.lends_fn(t),
            t => self.b.closure(t).is_some_and(|k| self.b.lent_result(&k)),
        }
    }
    /// Whether a set the scope fills holds a fn whose result borrows (R05.10.18). A set
    /// parameter's members are its callers', so its written result type speaks for it.
    fn set_lends(&self, s: &SetTy) -> bool {
        match s {
            SetTy::Closed(ms) => ms.iter().any(|m| match m {
                Member::Clo(c) => self.lends_fn(&Ty::Clo(Box::new(c.clone()))),
                Member::Sub(s) => self.set_lends(s),
            }),
            SetTy::Global(g, k) => {
                if let Some(&l) = self.b.set_lends.borrow().get(&(*g, *k)) {
                    return l;
                }
                self.b.set_lends.borrow_mut().insert((*g, *k), false);
                let set = self.b.global_set(*g, *k);
                let l = set.is_some_and(|s| self.set_lends(&s));
                self.b.set_lends.borrow_mut().insert((*g, *k), l);
                l
            }
            SetTy::Var(_)
            | SetTy::Open
            | SetTy::Param(_)
            | SetTy::RetSlot(_)
            | SetTy::AddedAt(_) => false,
        }
    }
    /// The top-level state the lambda of type `t` lends from, when its result borrows; else
    /// what its walks hold for as long as the value lives (R05.7.3).
    pub(super) fn lent_globals(&self, t: &Ty) -> Srcs {
        let Some(k) = self.b.closure(t) else {
            return Srcs::new();
        };
        let Some(f) = self.b.facts(&k) else {
            return Srcs::new();
        };
        let gs = if self.b.lent_result(&k) {
            &f.names
        } else {
            &f.walked
        };
        let src = |g| {
            if self.main {
                Src::Global(g)
            } else {
                Src::Static
            }
        };
        gs.iter().map(|&g| src(g)).collect()
    }
    /// What a call through the lending fn value `g` borrows: what `g` holds (or `g` itself,
    /// for a fn that owns its captures) and the call's heap arguments.
    pub(super) fn lent_call(&self, g: &Expr<Ty>, args: &[Arg<Ty>]) -> Srcs {
        let s = if let EK::Copy(p) | EK::Move(p) | EK::Pass(p, ..) | EK::Lent(p) = &g.kind {
            self.view(p)
        } else {
            self.value(g)
        };
        let mut s = self.uncaptured(s);
        let from: BTreeSet<usize> = (args.iter().enumerate())
            .filter(|(_, a)| !matches!(a, Arg::Value(x) if self.b.plain(&x.ty)))
            .map(|(k, _)| k)
            .collect();
        s.extend(self.lent_by(&from, args));
        s
    }
    /// `x` put where fn type `slot` is wanted: a lending fn fits only a `lends` result. A set
    /// the scope fills (a join, a binding, a global's) lends when a member does, so takes any.
    pub(super) fn owned_slot(&mut self, x: &Expr<Ty>, slot: &Ty, site: u32) {
        let Ty::Fn(_, r, s) = slot else { return };
        let filled = matches!(s, SetTy::Closed(_) | SetTy::Global(..) | SetTy::Var(_));
        if filled || matches!(**r, Ty::Lends(_)) || self.b.plain(r) || !self.lends_fn(&x.ty) {
            return;
        }
        let m = "this fn returns a value that borrows what it uses, but its fn type promises \
                 an owned result; return a `.clone()`, or write the type's result as `lends`";
        let lambda = (self.b.closure(&x.ty))
            .and_then(|k| self.b.facts(&k))
            .map_or_else(String::new, |f| f.name.clone());
        let log = self.b.log.at(&self.f.name);
        cpl_base::ev!(
            log,
            Own,
            Debug,
            "lend.owned_slot",
            lambda = lambda,
            slot = format!("{slot:?}")
        );
        self.err(site, m.to_string());
    }
    /// The fn arguments of a call, each against its parameter's declared fn type.
    pub(super) fn owned_args(&mut self, t: &Target<Ty>, args: &[Arg<Ty>]) {
        let Target::Fn(r) = t else { return };
        let tys = self.b.d.param_tys(r.decl);
        for (a, ty) in args.iter().zip(&tys) {
            if let Arg::Value(x) = a {
                self.owned_slot(x, ty, x.site);
            }
        }
    }
}

/// The globals body `i` names, and those its walks lend their generators.
pub(crate) fn globals_named(b: &Bodies, i: usize) -> (BTreeSet<usize>, BTreeSet<usize>) {
    fn globals(b: &Bodies, uses: Vec<Use>) -> BTreeSet<usize> {
        (uses.into_iter())
            .filter_map(|u| match u {
                Use::Read(p) | Use::Write(p) => match root(b, p)? {
                    Var::Global(g) => Some(g),
                    Var::Local(_) => None,
                },
                Use::Call(_) | Use::CallValue(_) => None,
            })
            .collect()
    }
    let f = b.funcs[i];
    let (mut named, mut walked) = (Vec::new(), Vec::new());
    uses_in(&f.body, &mut named);
    walked_args(&f.body, &mut walked);
    (globals(b, named), globals(b, walked))
}

/// The places the walks in `ss` lend to their generators.
fn walked_args<'e>(ss: &'e [Stmt<Ty>], out: &mut Vec<Use<'e>>) {
    for s in ss {
        match s {
            Stmt::Walk { body, .. } => walked_args(body, out),
            Stmt::Region { args, body, .. } => {
                crate::check::conflicts::uses_args(args, out);
                walked_args(body, out);
            }
            Stmt::If(_, a, b) | Stmt::Loop(a, b, _) => {
                walked_args(a, out);
                walked_args(b, out);
            }
            Stmt::Switch(_, arms) => arms.iter().for_each(|a| walked_args(a, out)),
            Stmt::Let(..)
            | Stmt::Assign(..)
            | Stmt::Expr(_)
            | Stmt::Break
            | Stmt::Continue
            | Stmt::Return(_)
            | Stmt::Check { .. }
            | Stmt::Yield(_)
            | Stmt::LendOut(_)
            | Stmt::Drop(_)
            | Stmt::Event(_)
            | Stmt::Fact(_) => {}
        }
    }
}
