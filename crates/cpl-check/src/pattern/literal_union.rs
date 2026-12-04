//! A literal where a literal union is expected is its variant (R02.2.2).
use super::*;

impl<'a> Infer<'a> {
    /// Literal `l` as the variant of the literal union `want` it names.
    pub(crate) fn union_literal(
        &mut self,
        l: &next::Literal,
        want: &Ty,
        span: Span,
    ) -> Option<TExpr> {
        let (e, i) = self.union_variant(l, want)?;
        let Ty::Struct(_, ts, _) = self.shallow(want) else {
            return None;
        };
        Some(self.variant(e, i, ts, &[], span))
    }
    /// What a literal pattern of the literal union `t` covers: its variant.
    pub(super) fn union_space(&self, e: &next::Expr, t: &Ty) -> Option<Space> {
        let next::Expr::Literal(l) = e else {
            return None;
        };
        let (_, i) = self.union_variant(l, t)?;
        Some(Space::Ctor(i, Vec::new()))
    }
    fn union_variant(&self, l: &next::Literal, t: &Ty) -> Option<(StructId, usize)> {
        let (e, _) = self.enum_of(t)?;
        if !cpl_items::lit_union::is_union_name(&self.items.s(e).name) {
            return None;
        }
        let text = match l.pieces() {
            Some(ps) => (ps.into_iter())
                .map(|p| match p {
                    next::StrPiece::Text(t) => Some(t),
                    next::StrPiece::Interp(_) => None,
                })
                .collect::<Option<String>>()?,
            None => char_value(l.token()?.text())?.to_string(),
        };
        Some((e, self.variant_named(e, &text)?))
    }
    /// Variant `v` of enum `e` as a pattern writes it: a literal union's as its literal.
    pub(super) fn union_ctor_name(&self, e: StructId, v: &str) -> String {
        let name = &self.items.s(e).name;
        if !cpl_items::lit_union::is_union_name(name) {
            return v.to_string();
        }
        let ch = format!("'{v}'");
        match name.split(" | ").any(|t| t == ch) {
            true => ch,
            false => format!("{v:?}"),
        }
    }
}
