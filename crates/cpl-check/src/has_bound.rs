//! `if T: Tr<A>:`, a test of a type against a bound inside a generic body (R08.2.9).
use super::*;
use cpl_base::unbuilt::Unbuilt;
use decls::TraitRef;

impl Infer<'_> {
    /// `if T: Tr<A>:`: a test of `T` against the bound, which each instance decides (R08.2.9).
    pub(super) fn has_bound(&mut self, c: &next::BoundCond, span: Span) -> TExpr {
        let error = TExpr {
            kind: TK::Error,
            ty: Ty::Error,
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
        if t == Ty::Error {
            return error;
        }
        TExpr {
            kind: TK::HasBound(t, r),
            ty: Ty::Bool,
            span,
        }
    }
    /// An inferred type argument solved to a range type no impl of `r` is for, where `Int` has
    /// one, is that `Int`: the range bounds what is read, and what the bound's ops make of it
    /// is an `Int` (R03.1.7), as `Prefix(a)` over `a: [V]1..=1e9` holds `Int` sums.
    pub(super) fn widened_targ(&mut self, open: &Ty, r: &TraitRef) -> bool {
        let (mut last, mut t) = (None, open.clone());
        while let Ty::Var(v) = t {
            last = Some(v);
            match &self.b.tys[v] {
                Some(n) => t = n.clone(),
                None => return false,
            }
        }
        let Some(v) = last else { return false };
        if !t.is_int_range() || !self.impls().holds(&Ty::Int, r) {
            return false;
        }
        self.own_var(v);
        self.b.tys[v] = Some(Ty::Int);
        self.trace_bound("bound", open, r, "waits: its range type reads as `Int`");
        true
    }
}
