//! Transfer domain bounds when returning a fresh result (R02.9.3).
use super::*;

impl Infer<'_> {
    /// `J` where a result's fresh `C` is wanted, each in the same place of one struct: `Range<J>`
    /// for a `domain C` slot, `Rooted<V, J, A>` for a `Rooted<V, _, A>`.
    pub(super) fn fresh_pairs(&self, have: &Ty, want: &Ty) -> Vec<(crate::DomId, crate::DomId)> {
        let (Ty::Struct(s1, a, _), Ty::Struct(s2, b, _)) = (have, want) else {
            return Vec::new();
        };
        if s1 != s2 {
            return Vec::new();
        }
        // A forwarded tuple can mention the same fresh key in both its
        // domain slot and its payload. Transfer its bounds exactly once.
        if self.is_tuple(*s1) {
            let mut pairs = Vec::new();
            for (x, y) in a.iter().zip(b) {
                for pair in self.fresh_pairs(&self.shallow(x), &self.shallow(y)) {
                    // The payload must agree with the key already bound
                    // by a domain slot. Leave any other key for unify to reject.
                    if !pairs.iter().any(|(_, target)| target == &pair.1) {
                        pairs.push(pair);
                    }
                }
            }
            return pairs;
        }
        a.iter()
            .zip(b)
            .filter_map(|(x, y)| {
                let (Ty::Dom(j), Ty::Dom(c)) = (self.shallow(x), self.shallow(y)) else {
                    return None;
                };
                (j != c
                    && self.doms.fresh_dom(&c)
                    && crate::pattern::holds_dom(&self.b.env.ret.0, &c))
                .then_some((j, c))
            })
            .collect()
    }
    /// Returning `J` as the result's fresh `C`: `C` takes `J`'s ends, and in this body `J`
    /// stands for `C`, so `[J]T` is the result's `[C]T` (R02.9.3).
    pub(super) fn return_fresh(
        &mut self,
        pairs: Vec<(crate::DomId, crate::DomId)>,
        e: TExpr,
        want: Ty,
    ) -> TExpr {
        let span = e.span;
        let var = |r| TExpr {
            kind: TK::Var(r),
            ty: Ty::Int,
            span,
        };
        // The value first: a call's result sets `J`'s ends as it returns.
        let (mut pre, e) = self.held(e);
        for (j, c) in pairs {
            self.load_fresh(&[&j, &c]);
            self.sticky.fresh_eq.push((j.clone(), c.clone()));
            let (from, to) = (&self.sticky.domains[&j], &self.sticky.domains[&c]);
            pre.push(TStmt::Assign(var(to.lo), var(from.lo)));
            pre.push(TStmt::Assign(var(to.len), var(from.len)));
        }
        crate::expr::block(pre, TExpr { ty: want, ..e })
    }
}
