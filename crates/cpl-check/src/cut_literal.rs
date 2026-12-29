//! What converts to a cut where one is expected (R04.2.18, R04.4.30).
use super::*;

impl<'a> Infer<'a> {
    /// `e` as the cut `want`, or `e` back when it converts to none. An integer range's cut
    /// before `x` is `x` (R04.4.30): a cut of `Int` where one of an anonymous range is wanted
    /// is that cut, checked to be one of its cuts. An integer literal is that cut (R04.2.18).
    pub(super) fn as_cut(&mut self, have: &Ty, e: TExpr, want: &Ty) -> Result<TExpr, Box<TExpr>> {
        if let Some(d) = self.int_cut_into(have, want) {
            return Ok(self.int_cut_as(e, d, want.clone()));
        }
        let (Ty::Int, TK::Int(_) | TK::Neg(_)) = (have, &e.kind) else {
            return Err(Box::new(e));
        };
        let Some(d @ (Ty::Dom(_) | Ty::Range(..))) = self.cut_domain(want) else {
            return Err(Box::new(e));
        };
        let span = e.span;
        let k = self.literal_cut_count(d, e);
        Ok(TExpr {
            kind: TK::Struct(vec![k]),
            ty: want.clone(),
            span,
        })
    }
    /// Literal `i` as the count of positions before the cut of `dty` it names: a declared
    /// domain's cut `k` is the one `Int` makes `k` (R04.2.16); an integer range's is the cut
    /// before position `k` (R04.4.30).
    fn literal_cut_count(&mut self, dty: Ty, i: TExpr) -> TExpr {
        let Ty::Dom(d) = &dty else {
            return self.cut_ordinal(dty, i);
        };
        if self.sticky.domains[d].anonymous() {
            return self.cut_ordinal(dty, i);
        }
        let k = match (&i.kind, literal_int(&i)) {
            (TK::Neg(_), Some(v)) => -v,
            (_, Some(k)) => k,
            (_, None) => return i,
        };
        let (least, most) = self.sticky.domains[d].within;
        let past = least
            .zip(most)
            .is_some_and(|(l, m)| k > m.saturating_sub(l).saturating_add(1));
        if k < 0 || past {
            let name = self.sticky.domains[d].name.clone();
            self.err(
                i.span,
                Msg::verdict(
                    cpl_diag::codes::RANGE_STORE_CONST,
                    format!("`{k}` is never a cut of `{name}`"),
                ),
            );
        }
        i
    }
}

/// The literal `k` of `i`, or of `-k`.
fn literal_int(i: &TExpr) -> Option<i64> {
    if let TK::Neg(n) = &i.kind {
        return literal_int(n);
    }
    if let TK::Int(k) = i.kind {
        return Some(k);
    }
    None
}
