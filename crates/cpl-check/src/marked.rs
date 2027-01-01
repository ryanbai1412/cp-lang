//! Calls the checker makes of a std fn it finds by its role.

use super::*;

impl Infer<'_> {
    /// A call of std's fn marked `@marker`, with arguments already typed.
    pub(super) fn marked_call(
        &mut self,
        decl: Option<FnId>,
        marker: &str,
        args: Vec<TExpr>,
        span: Span,
    ) -> TExpr {
        self.marked_call_with(decl, Vec::new(), marker, args, span)
    }
    /// `marked_call` with the fn's type arguments given, for one whose arguments cannot say them.
    pub(super) fn marked_call_with(
        &mut self,
        decl: Option<FnId>,
        targs: Vec<Ty>,
        marker: &str,
        args: Vec<TExpr>,
        span: Span,
    ) -> TExpr {
        let Some(decl) = decl else {
            let said = self.fail(span, Msg::internal(format!("no fn is marked `@{marker}`")));
            return TExpr {
                kind: TK::Error,
                ty: Ty::Error(said),
                span,
            };
        };
        let f = self.fnref(decl, targs, Vec::new(), span);
        let ty = self.ret_ty(&f);
        let fd = self.items.f(f.decl);
        let sub = Subst {
            tys: &f.targs,
            sets: &f.sets,
        };
        let params: Vec<Ty> = fd.params.iter().map(|p| sub.ty(&p.ty)).collect();
        let args = args
            .into_iter()
            .zip(&params)
            .enumerate()
            .map(|(k, (a, p))| TArg::Value(self.coerce(a, p, Why::Param(decl, k))))
            .collect();
        TExpr {
            kind: TK::Call {
                f,
                recv: None,
                args,
            },
            ty,
            span,
        }
    }
}
