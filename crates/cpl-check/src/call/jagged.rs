//! Bounds that depend on arguments at the call site.
use super::*;

impl Infer<'_> {
    /// `f(a, b)` for `fn f(n: 0..=30, k: 0..=n)`: each argument is bound to its parameter's
    /// name, so `k`'s written range reads `n` as `a`, and `b` is checked into it here, at the
    /// call, where an ordinary range parameter's argument is (R06.4.1).
    pub(super) fn check_jagged(
        &mut self,
        formals: &[Formal<'_>],
        out: &mut [TArg],
        pre: &mut Vec<TStmt>,
    ) {
        self.b.env.scopes.push(Default::default());
        for (f, a) in formals.iter().zip(out.iter_mut()) {
            if let (TArg::Value(v), false) = (a, f.variadic) {
                let ty = v.ty.clone();
                let tmp = self.bind(f.name, ty.clone());
                let read = TExpr {
                    kind: TK::Var(tmp),
                    ty,
                    span: v.span,
                };
                pre.push(TStmt::Let(tmp, std::mem::replace(v, read)));
            }
        }
        for (f, a) in formals.iter().zip(out.iter()) {
            let (Some(w), TArg::Value(v)) = (&f.written, a) else {
                continue;
            };
            if let Some(checks) = self.spelled_arg(w, v) {
                pre.extend(checks);
                continue;
            }
            if let next::Type::Path(p) = w {
                if let Some(next::GenericArg::Type(inner @ next::Type::Range(_))) =
                    p.generic_args().and_then(|args| args.args().next())
                {
                    let ty = self.unrecorded(|cx| cx.body_ty_open(&inner, &[], pre, false));
                    self.walk_value(
                        v.clone(),
                        &[],
                        |cx, item, out| {
                            cx.check_reach(item, &ty, &inner, out);
                        },
                        v.span,
                        pre,
                    );
                    continue;
                }
            }
            let ty = self.unrecorded(|cx| cx.body_ty_open(w, &[], pre, false));
            self.check_reach(v.clone(), &ty, w, pre);
        }
        self.b.env.scopes.pop();
    }

    fn check_reach(&mut self, v: TExpr, ty: &Ty, written: &next::Type, out: &mut Vec<TStmt>) {
        let checked = self.coerce(v, ty, Why::Written(self.at(written)));
        let tmp = self.temp("$jagged", ty.clone());
        out.push(TStmt::Let(tmp, checked));
    }
}
