//! `if T: Tr<A>:`, a test of a type against a bound inside a generic body (R08.2.9).
use super::*;
use cpl_base::unbuilt::Unbuilt;
use cpl_ty::ty::Cause;
use decls::TraitRef;

impl Infer<'_> {
    /// `if T: Tr<A>:`: a test of `T` against the bound, which each instance decides (R08.2.9).
    pub(super) fn has_bound(&mut self, c: &next::BoundCond, span: Span) -> TExpr {
        let error = TExpr {
            kind: TK::Error,
            ty: Ty::Error(Cause::Pending),
            span,
        };
        let mut pre = Vec::new();
        let Some(subject) = c.subject() else {
            return error;
        };
        let t = self.body_ty(&subject, &mut pre);
        let mut bounds = c
            .bound()
            .into_iter()
            .flat_map(|b| b.types().collect::<Vec<_>>());
        let (Some(next::Type::Path(bound)), None) = (bounds.next(), bounds.next()) else {
            self.err(span, Unbuilt::BoundNotNamed);
            return error;
        };
        let name: Vec<String> = bound.segments().map(|s| s.text().to_string()).collect();
        let name = name.join(".");
        let found = self
            .syms
            .get(&name)
            .and_then(|n| self.names.named(self.b.module, n));
        let Some(decls::Named::Trait(tr)) = found else {
            let code = cpl_diag::codes::UNKNOWN_TYPE;
            let at = self.at(&bound);
            self.err(at, Msg::verdict(code, format!("unknown trait `{name}`")));
            return error;
        };
        let written: Vec<next::GenericArg> = bound
            .generic_args()
            .map_or_else(Vec::new, |g| g.args().collect());
        let mut args = Vec::new();
        for a in written {
            let next::GenericArg::Type(a) = a else {
                self.err(span, Unbuilt::BoundNotNamed);
                return error;
            };
            args.push(self.body_ty_open(&a, &[], &mut pre, true));
        }
        let r = decls::with_defaults(self.items, TraitRef { tr, args }, &t);
        if t.is_error() {
            return error;
        }
        TExpr {
            kind: TK::HasBound(t, r),
            ty: Ty::Bool,
            span,
        }
    }
}
