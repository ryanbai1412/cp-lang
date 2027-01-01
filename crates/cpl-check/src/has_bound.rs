//! `if T: Tr<A>:`, a test of a type against a bound inside a generic body (R08.2.9).
use super::*;
use cpl_base::unbuilt::Unbuilt;
use decls::TraitRef;

impl Infer<'_> {
    /// `if T: Tr<A>:`: a test of `T` against the bound, which each instance decides (R08.2.9).
    pub(super) fn has_bound(&mut self, c: &next::BoundCond, span: Span) -> TExpr {
        let mut pre = Vec::new();
        let Some(subject) = c.subject() else {
            return self.unread(span);
        };
        let t = self.body_ty(&subject, &mut pre);
        let mut bounds = c
            .bound()
            .into_iter()
            .flat_map(|b| b.types().collect::<Vec<_>>());
        let (Some(next::Type::Path(bound)), None) = (bounds.next(), bounds.next()) else {
            let said = self.fail(span, Unbuilt::BoundNotNamed);
            return Self::error_said(span, said);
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
            let said = self.fail(at, Msg::verdict(code, format!("unknown trait `{name}`")));
            return Self::error_said(span, said);
        };
        let written: Vec<next::GenericArg> = bound
            .generic_args()
            .map_or_else(Vec::new, |g| g.args().collect());
        // Bare tests can leave the arguments open. An extra argument would
        // silently disappear when matching the impl's argument prefix.
        let slots = self.items.t(tr).defaults.len();
        if written.len() > slots {
            let msg = decls::wrong_type_arg_count(&name, slots, written.len());
            let said = self.fail(self.at(&bound), msg);
            return Self::error_said(span, said);
        }
        let mut args = Vec::new();
        for a in written {
            let next::GenericArg::Type(a) = a else {
                let said = self.fail(span, Unbuilt::BoundNotNamed);
                return Self::error_said(span, said);
            };
            args.push(self.body_ty_open(&a, &[], &mut pre, true));
        }
        let r = decls::with_defaults(self.items, TraitRef { tr, args }, &t);
        if t.is_error() {
            return Self::error_said(span, self.error_of(&t, span));
        }
        TExpr {
            kind: TK::HasBound(t, r),
            ty: Ty::Bool,
            span,
        }
    }
}
