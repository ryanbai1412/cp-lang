//! Fn values whose results borrow (R05.10.18, decision 772). A call through `A -> lends R`, or
//! through a lambda whose body returns a lend, borrows the fn value's sources and the call's
//! read arguments. A lambda like that can't go where a fn type promises an owned result.
use super::{Keep, Src, Srcs};
use crate::check::conflicts::{uses_in, Use};
use crate::check::{root, Var};
use cpl_ir::ir::{Arg, Expr, Place, Stmt, Target, EK};
use cpl_ty::ty::{Member, SetTy, Ty};
use std::collections::BTreeSet;

/// How deep one lambda's check looks into the lambdas it calls; a recursive lambda lends
/// through its other returns, so a cut-off call counts as owned.
const NEST: u8 = 2;

impl Keep<'_> {
    /// Whether a call through a fn value of type `t` returns a lend.
    pub(super) fn lends_fn(&self, t: &Ty) -> bool {
        match t {
            Ty::Fn(_, r, s) => matches!(**r, Ty::Lends(_)) || self.set_lends(s),
            Ty::Mut(t) => self.lends_fn(t),
            t => self.b.closure(t).is_some_and(|j| self.body_lends(j)),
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
                let l = self.b.fed(*g, *k).iter().any(|t| self.lends_fn(t));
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
    /// Whether lambda body `j` returns a value borrowing its captures, its read parameters or
    /// top-level state.
    fn body_lends(&self, j: usize) -> bool {
        if let Some(&l) = self.b.lends.borrow().get(&j) {
            return l;
        }
        if self.nest >= NEST {
            return false;
        }
        let mut k = Keep::new(self.b, j);
        k.nest = self.nest + 1;
        k.run();
        self.b.lends.borrow_mut().insert(j, k.returns_lent);
        k.returns_lent
    }
    /// The top-level state the lambda of type `t` lends from, when its result borrows.
    pub(super) fn lent_globals(&self, t: &Ty) -> Srcs {
        let Some(j) = self.b.closure(t) else {
            return Srcs::new();
        };
        let mut uses = Vec::new();
        if self.body_lends(j) {
            uses_in(&self.b.funcs[j].body, &mut uses);
        } else {
            // A generator's body holds what it walks for as long as the value lives (R05.7.3).
            walked_args(&self.b.funcs[j].body, &mut uses);
        }
        (uses.into_iter())
            .filter_map(|u| match u {
                Use::Read(p) | Use::Write(p) => self.global_src(p),
                Use::Call(_) | Use::CallValue(_) => None,
            })
            .collect()
    }
    fn global_src(&self, p: &Place<Ty>) -> Option<Src> {
        match root(self.b, p)? {
            Var::Global(g) if self.main => Some(Src::Global(g)),
            Var::Global(_) => Some(Src::Static),
            Var::Local(_) => None,
        }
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
        let lambda =
            (self.b.closure(&x.ty)).map_or_else(String::new, |j| self.b.funcs[j].name.to_string());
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
