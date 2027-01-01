//! Adapt function items to the parameters of a function slot.
use super::*;
use crate::call::CallArg;
use cpl_base::ids::NodeId;

fn omits_tail(fd: &decls::FnDecl, k: usize) -> bool {
    fd.params.len() > k
        && fd.params[k..]
            .iter()
            .all(|p| p.default.is_some() || p.variadic)
        && !fd.params[..k].iter().any(|p| p.variadic)
}

impl<'a> Infer<'a> {
    /// A declared fn passed where a fn of fewer parameters is wanted: its defaults fill the rest,
    /// so `xs.map(bump)` is `xs.map(x => bump(x))` (R06.1.8); or where one taking an entry is.
    pub(crate) fn filled(
        &mut self,
        n: &str,
        want: Option<&Ty>,
        span: Span,
        id: Option<NodeId>,
    ) -> Option<TExpr> {
        let Some(Ty::Fn(ps, ..)) = want.map(|w| self.shallow(w)) else {
            return None;
        };
        let f = (self.fn_named(self.b.module, n)).filter(|_| self.lookup(n).is_none())?;
        // A fn given where its parameter is wanted as an entry reads the entry as its value:
        // `(0..h).find(p).map(probe)` with `probe(r: Int)` (decision 814).
        let reads = |cx: &Self| ps.iter().any(|p| cx.reads_by_coerce(&cx.zonk(p)));
        let fd = self.items.f(f);
        let fewer =
            fd.params.len() > ps.len() && fd.params[ps.len()..].iter().all(|p| p.default.is_some());
        if !fewer && !(fd.params.len() == ps.len() && reads(self)) {
            return None;
        }
        Some(self.forwarding(n, ps.len(), want, (span, id)))
    }
    /// `(a, ..) => n(a, ..)`: a lambda of `k` parameters that calls the fn `n` with them; the
    /// name at `span`, its token `id` when written, resolves to the fn that call takes.
    fn forwarding(
        &mut self,
        n: &str,
        k: usize,
        want: Option<&Ty>,
        (span, id): (Span, Option<NodeId>),
    ) -> TExpr {
        self.forward(k, want, span, |cx, args, ret| {
            cx.call_named(CalleeName { name: n, id }, &[], args, span, Some(ret))
        })
    }

    /// A held fn item retains its resolved declaration even when the name is shadowed.
    pub(crate) fn forward_item(
        &mut self,
        f: &FnRef,
        k: usize,
        want: &Ty,
        span: Span,
    ) -> Option<TExpr> {
        let fd = self.items.f(f.decl);
        if fd.self_mode != SelfMode::None || !omits_tail(fd, k) {
            return None;
        }
        Some(self.forward(k, Some(want), span, |cx, args, ret| {
            cx.call_fn(f.clone(), None, args, span, Some(ret))
        }))
    }

    /// Bind the receiver once, outside the callback. Leave existing places
    /// available to ordinary capture analysis instead of copying their storage.
    pub(crate) fn bound_method(
        &mut self,
        f: FnRef,
        recv: TExpr,
        want: Option<&Ty>,
        arity: usize,
        span: Span,
    ) -> TExpr {
        let mut setup = Vec::new();
        let saved = if matches!(recv.kind, TK::Var(_)) {
            recv
        } else {
            self.hold(recv, "$receiver", &mut setup)
        };
        let body = self.forward(arity, want, span, |cx, args, ret| {
            cx.call_method(f, TArg::Value(saved), None, Some(args), span, Some(ret))
        });
        if setup.is_empty() {
            return body;
        }
        TExpr {
            ty: body.ty.clone(),
            kind: TK::Block(setup, Some(Box::new(body))),
            span,
        }
    }

    fn forward(
        &mut self,
        k: usize,
        want: Option<&Ty>,
        span: Span,
        call: impl FnOnce(&mut Infer<'a>, &[CallArg], &Ty) -> TExpr,
    ) -> TExpr {
        let params = (0..k)
            .map(|_| LamParam {
                pat: None,
                ty: None,
                mutable: false,
            })
            .collect();
        let body = move |cx: &mut Infer<'a>, xs: Vec<TExpr>, ret: &Ty| {
            let args: Vec<CallArg> = (xs.into_iter())
                .map(|x| CallArg::held(None, x, span))
                .collect();
            call(cx, &args, ret)
        };
        self.lambda(params, None, LamBody::Built(Box::new(body)), want, span)
    }

    /// A fn item named where a fn of fewer parameters is wanted, each one it leaves out defaulted
    /// or variadic: `(a, ..) => f(a, ..)`, so a call through the value fills the rest from their
    /// defaults (R06.1.5) and gives a variadic none, as `max` passed as `(T, T) -> T`.
    pub(crate) fn defaulted_fn_value(
        &mut self,
        n: &str,
        (span, id): (Span, Option<NodeId>),
        want: Option<&Ty>,
    ) -> Option<TExpr> {
        let Ty::Fn(ps, ..) = self.shallow_ref(want?) else {
            return None;
        };
        let d = self
            .fn_named(self.b.module, n)
            .filter(|_| self.declared(n))?;
        let fd = self.items.f(d);
        if !omits_tail(fd, ps.len()) {
            return None;
        }
        Some(self.forwarding(n, ps.len(), want, (span, id)))
    }
}
