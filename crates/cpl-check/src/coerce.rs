//! The rows of `coerce` that build a conversion of their own (check.md 4.5, K4b): each is one
//! spec rule's node, picked by `coerce`'s match on the two shapes.

use super::member::Called;
use super::*;
use cpl_ty::ty::End;

impl Infer<'_> {
    /// Into `RangeTo`: an `Int` checked to lie below `d`'s end `m`, plus `k` (R03.1.10).
    pub(super) fn range_to_store(
        &mut self,
        e: TExpr,
        d: &Ty,
        m: FnId,
        (lo, k): (i64, i64),
        want_s: &Ty,
    ) -> TExpr {
        let span = e.span;
        let int = |i| TExpr {
            kind: TK::Int(i),
            ty: Ty::Int,
            span,
        };
        let text = self.items.f(m).name.clone();
        let name = Called {
            id: None,
            text: &text,
            sym: self.syms.get(&text),
            span,
        };
        let Some(end) = self.domain_fn_of(d.clone(), m, name, None, span) else {
            let what = format!("`{}` has no `{}`", self.show(d), text);
            self.err(span, Msg::verdict(cpl_diag::codes::UNKNOWN_FIELD, what));
            return TExpr {
                ty: want_s.clone(),
                ..e
            };
        };
        let end = match k {
            0 => end,
            k => TExpr {
                kind: TK::Bin(BinOp::Add, Box::new(end), Box::new(int(k))),
                ty: Ty::Int,
                span,
            },
        };
        let v = TExpr { ty: Ty::Int, ..e };
        let v = self.checked_between(v, Some(int(lo)), Some(end), span);
        TExpr {
            ty: want_s.clone(),
            ..v
        }
    }
    /// Into a `let`'s range type: an `Int` checked between its ends (R03.1.10).
    pub(super) fn range_of_store(&mut self, e: TExpr, r: &RangeRef, want_s: &Ty) -> TExpr {
        let span = e.span;
        let end = |v: Option<VarRef>| {
            v.map(|v| TExpr {
                kind: TK::Var(v),
                ty: Ty::Int,
                span,
            })
        };
        // Each end's slot keeps what it can be, so a store is proved as with fixed ends.
        let held = |v: Option<VarRef>, open: i64| match v {
            Some(v) => self.b.let_ranges.get(&v).copied(),
            None => Some((open, open)),
        };
        let RangeInfo { lo, hi, .. } = self.range_info(r);
        let (least, most) = (held(lo, i64::MIN), held(hi, i64::MAX));
        if let Some(done) = self.proved_store(&e, least, most, want_s, span) {
            return done;
        }
        let (lo, hi) = (end(lo), end(hi));
        let v = TExpr { ty: Ty::Int, ..e };
        let v = self.checked_between(v, lo, hi, span);
        TExpr {
            ty: want_s.clone(),
            ..v
        }
    }
    /// Into a range type with known ends: an `Int` checked between them (R03.1.10).
    pub(super) fn range_ends_store(
        &mut self,
        e: TExpr,
        (lo, hi, inclusive): (&End, &End, bool),
        want_s: &Ty,
    ) -> TExpr {
        let span = e.span;
        let (lo, hi) = (lo.clone(), hi.clone());
        // A top-level `let` end lies in its declared range: a constant outside every
        // value the range can take is an error now, and a value inside every one needs
        // no check (R03.1.10).
        let least = lo.bounds();
        let most = (hi.bounds()).map(|(a, b)| match inclusive {
            true => (a, b),
            false => (a.saturating_sub(1), b.saturating_sub(1)),
        });
        if let Some(done) = self.proved_store(&e, least, most, want_s, span) {
            return done;
        }
        let lo = self.range_end(&lo, false, span);
        let hi = self.range_end(&hi, !inclusive, span);
        let v = TExpr { ty: Ty::Int, ..e };
        let v = self.checked_between(v, Some(lo), Some(hi), span);
        TExpr {
            ty: want_s.clone(),
            ..v
        }
    }
    /// Into `lo..hi`: an `Int` checked between, or proved there (R03.1.10, R02.10.2).
    pub(super) fn range_store(&mut self, e: TExpr, lo: i64, hi: i64, want_s: &Ty) -> TExpr {
        let span = e.span;
        // A constant is checked here, not when the program runs (R03.1.10), and so is
        // arithmetic on the `let`s that keep one (R02.10.2); a value known to fit needs
        // no check.
        if let Some(done) = self.proved_store(&e, Some((lo, lo)), Some((hi, hi)), want_s, span) {
            return done;
        }
        let int = |i| TExpr {
            kind: TK::Int(i),
            ty: Ty::Int,
            span,
        };
        let v = TExpr { ty: Ty::Int, ..e };
        let v = self.checked_between(v, Some(int(lo)), Some(int(hi)), span);
        TExpr {
            ty: want_s.clone(),
            ..v
        }
    }
}
