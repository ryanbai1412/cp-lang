//! Calls: of a fn, of a bound's method and of a fn value, and a fn named as a value.
use cpl_base::sym::Sym;
use cpl_items::decls::TraitRef;

use super::*;

/// A bound's method a call names, less its receiver and arguments.
pub(super) struct TraitCall<'a> {
    pub tr: &'a TraitRef,
    pub method: Sym,
    pub self_ty: &'a Ty,
    pub targs: &'a [Ty],
    pub sets: &'a [SetTy],
    pub ctx: u64,
}

impl Lw<'_> {
    pub(super) fn call(
        &mut self,
        e: &TExpr,
        site: Site,
        f: &FnRef,
        recv: Option<&TArg>,
        args: &[TArg],
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        // Where asserts are off, `debug(x)` is `x` and `debug(a, b)` is nothing, so a
        // submission writes nothing (Rtrace.4).
        let role = |r| self.items.role_fn(r) == Some(f.decl);
        let first = args.first().filter(|_| role(cpl_ty::roles::Role::Debug));
        let one = if let Some(TArg::Value(_, x)) = first {
            Some(x)
        } else {
            None
        };
        if one.is_some() || role(cpl_ty::roles::Role::DebugAll) {
            let asserts = cpl_base::build::CheckName::Asserts;
            return self.by_kept(&[asserts], &e.ty, site, out, |lw, on, t, out| {
                let v = match (on.keeps(asserts), one) {
                    (true, _) => {
                        let call = lw.call_written(e, site, f, recv, args, out);
                        lw.spill(call, out)
                    }
                    (false, Some(x)) => lw.expr(x, out),
                    (false, None) => {
                        // Keep argument effects such as consuming input, just as for debug(x).
                        // The final argument is the log label.
                        if let Some((_, values)) = args.split_last() {
                            lw.args(None, values, out);
                        }
                        at(e, site, EK::Unit)
                    }
                };
                out.push(Stmt::Let(t, v));
            });
        }
        self.call_written(e, site, f, recv, args, out)
    }
    /// A call of fn `f` as written.
    fn call_written(
        &mut self,
        e: &TExpr,
        site: Site,
        f: &FnRef,
        recv: Option<&TArg>,
        args: &[TArg],
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let ty = e.ty.clone();
        let mk = |kind| at(e, site, kind);
        let fd = self.items.f(f.decl);
        let a = self.args(recv, args, out);
        // A trait's intrinsic fn was checked into a body (`Domain`'s), called as any fn.
        let inline = fd.intrinsic.filter(|_| !(self.checked)(f.decl));
        if let Some(n) = inline {
            let op = n.op().unwrap_or_else(|| {
                let name = n.id().to_string();
                self.refuse_node(Unbuilt::Intrinsic { name }, e);
                Intr::RawGet
            });
            // A check std makes is off where its name is, as one the compiler makes (R09.3.10).
            if let Some(k) = op.check() {
                let c = mk(intrinsic::operation(op, a, site));
                self.checking(k, out, |lw, out| lw.effect(c, out));
                return mk(EK::Unit);
            }
            mk(intrinsic::operation(op, a, site))
        } else {
            Expr {
                site,
                kind: EK::Call(Target::Fn(f.clone()), a, site),
                ty: ty.clone(),
            }
        }
    }
    pub(super) fn call_trait(
        &mut self,
        e: &TExpr,
        site: Site,
        to: TraitCall,
        recv: Option<&TArg>,
        args: &[TArg],
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let a = self.args(recv, args, out);
        let self_ty = match recv {
            Some(r) => Self::self_ty(r),
            None => to.self_ty.clone(),
        };
        let target = Target::Trait {
            tr: to.tr.tr,
            args: to.tr.args.clone(),
            method: to.method,
            self_ty,
            targs: to.targs.to_vec(),
            sets: to.sets.to_vec(),
            ret: e.ty.clone(),
            ctx: to.ctx,
        };
        at(e, site, EK::Call(target, a, site))
    }
    pub(super) fn call_value(
        &mut self,
        e: &TExpr,
        site: Site,
        callee: &TExpr,
        args: &[TArg],
        out: &mut Vec<Stmt<Ty>>,
    ) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        let mut s = self.seq_start();
        let f = self.push(&mut s, callee, out, Self::operand);
        let pending = self.args_into(&mut s, None, args, out);
        let mut done = s.finish();
        let c = done.take(f);
        let a = self.pass_args(&mut done, pending, out);
        let call = mk(EK::CallValue(Box::new(c), a, site));
        self.spill(call, out)
    }
    pub(super) fn fn_item(&mut self, e: &TExpr, site: Site, f: &FnRef) -> Expr<Ty> {
        let mk = |kind| at(e, site, kind);
        let intrinsic = self.items.f(f.decl).intrinsic.is_some();
        if intrinsic && !(self.checked)(f.decl) && !self.out.intrinsic_values.contains(&f.decl) {
            self.out.intrinsic_values.push(f.decl);
        }
        mk(EK::MakeClosure(vec![]))
    }
    /// The receiver type a bound's method is picked by; ownership marks it lent where the
    /// receiver is (`cpl_own::lent`).
    pub(super) fn self_ty(recv: &TArg) -> Ty {
        recv.expr().ty.clone()
    }
}
