//! The implicit conversions (check.md 4.5, K4b): `COERCIONS` names each with the spec rule it
//! is, `coerce` logs the row it takes, and the rows that build a node of their own are here.

use super::member::Called;
use super::variants::int_conversion;
use super::*;
use cpl_ty::ty::End;

/// One implicit conversion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Fresh,
    Optional,
    Marked,
    FromInt,
    Cut,
    PositionInt,
    IntPosition,
    Wide,
    U64Lit,
    F64Lit,
    Parts,
    RangeLoad,
    SameRange,
    SubRange,
    SubRangeCells,
    RangeStore,
    CloFn,
    FnFn,
    WidenSets,
    Read,
    Fill,
    Piece,
}

/// Every implicit conversion with the spec rule it is. R04.4.22 closes the list: `xtask arch`
/// fails when one of its rules has no row here or no case (check.coercion-table). `Fill` is
/// built by `fill` and `Piece` by `domain_range`; the rest are `coerce`'s.
pub(super) const COERCIONS: [(Row, &str); 22] = [
    (Row::Fresh, "R02.9.3"),
    (Row::Optional, "R04.4.23"),
    (Row::Marked, "R06.4.12"),
    (Row::FromInt, "R04.4.28"),
    (Row::Cut, "R04.4.30"),
    (Row::PositionInt, "R04.3.4"),
    (Row::IntPosition, "R04.4.25"),
    (Row::Wide, "R04.4.34"),
    (Row::U64Lit, "R01.4.1"),
    (Row::F64Lit, "R01.4.2"),
    (Row::Parts, "R03.1.4"),
    (Row::RangeLoad, "R04.4.24"),
    (Row::SameRange, "R04.4.24"),
    (Row::SubRange, "R04.4.24"),
    (Row::SubRangeCells, "R04.4.24"),
    (Row::RangeStore, "R04.4.24"),
    (Row::CloFn, "R06.2.5"),
    (Row::FnFn, "R08.1.10"),
    (Row::WidenSets, "R06.2.5"),
    (Row::Read, "R07.4.17"),
    (Row::Fill, "R04.4.27"),
    (Row::Piece, "R04.4.26"),
];

#[cfg(test)]
/// The kind of type a row's guard looks at, coarse enough to compare rows without a checker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Any,
    /// `Int`, a literal included.
    Int,
    /// An integer literal.
    Lit,
    /// An integer range type, `lo..=hi`.
    Bounded,
    /// A range of positions or cuts: `RangeOf`, `RangeTo`, `RangeEnds`.
    Ranged,
    Dom,
    U64,
    I128,
    F64,
    Struct,
    Cells,
    Optional,
    Tuple,
    Cuts,
    Fn,
    Clo,
}

#[cfg(test)]
impl Shape {
    /// Whether one type can have both shapes.
    fn meets(self, other: Shape) -> bool {
        use Shape::*;
        let within = |a, b| match (a, b) {
            (Lit, Int) => true,
            (Optional | Tuple | Cuts | Cells, Struct) => true,
            (_, Any) => true,
            _ => a == b,
        };
        within(self, other) || within(other, self)
    }
}

#[cfg(test)]
impl Row {
    /// The (have, want) shapes the row's guard can take. `Fill` and `Piece` are built at their
    /// own sites, never by `coerce`, so they meet no row.
    fn shapes(self) -> &'static [(Shape, Shape)] {
        use Shape::*;
        match self {
            Row::Fresh | Row::Marked | Row::WidenSets => &[(Struct, Struct)],
            Row::Optional => &[(Any, Optional)],
            Row::FromInt => &[(Int, Struct), (Bounded, Struct)],
            Row::Cut => &[(Cuts, Cuts), (Lit, Cuts)],
            Row::PositionInt => &[(Dom, Int)],
            Row::IntPosition => &[(Int, Dom)],
            Row::Wide => &[(Int, I128), (Bounded, I128)],
            Row::U64Lit => &[(Lit, U64)],
            Row::F64Lit => &[(Lit, F64)],
            Row::Parts => &[(Tuple, Tuple)],
            Row::RangeLoad => &[(Bounded, Int)],
            Row::SameRange => &[(Ranged, Ranged)],
            Row::SubRangeCells => &[(Cells, Cells)],
            Row::SubRange => &[(Bounded, Bounded)],
            Row::RangeStore => &[
                (Int, Ranged),
                (Int, Bounded),
                (Bounded, Ranged),
                (Bounded, Bounded),
            ],
            Row::CloFn => &[(Clo, Fn)],
            Row::FnFn => &[(Fn, Fn)],
            Row::Read => &[(Struct, Any)],
            Row::Fill | Row::Piece => &[],
        }
    }
}

#[cfg(test)]
/// The pairs of rows whose shapes meet, earlier row first: `coerce` tries rows in `COERCIONS`
/// order, so the earlier one's finer guard decides. A new overlap is listed here or the test
/// fails (check.coercion-table).
const OVERLAPS: &[(Row, Row)] = &[
    (Row::Fresh, Row::Optional),
    (Row::Fresh, Row::Marked),
    (Row::Fresh, Row::Cut),
    (Row::Fresh, Row::SubRangeCells),
    (Row::Fresh, Row::Parts),
    (Row::Fresh, Row::WidenSets),
    (Row::Fresh, Row::Read),
    (Row::Optional, Row::Marked),
    (Row::Optional, Row::FromInt),
    (Row::Optional, Row::WidenSets),
    (Row::Optional, Row::Read),
    (Row::Marked, Row::Cut),
    (Row::Marked, Row::SubRangeCells),
    (Row::Marked, Row::Parts),
    (Row::Marked, Row::WidenSets),
    (Row::Marked, Row::Read),
    (Row::FromInt, Row::Cut),
    (Row::Cut, Row::WidenSets),
    (Row::Cut, Row::Read),
    (Row::SubRange, Row::RangeStore),
    (Row::SubRangeCells, Row::WidenSets),
    (Row::SubRangeCells, Row::Read),
    (Row::Parts, Row::WidenSets),
    (Row::Parts, Row::Read),
    (Row::WidenSets, Row::Read),
];

impl Infer<'_> {
    /// An `Int` operand of `+`, `-` or `*` beside a struct whose impl of it takes that struct
    /// is one, by the struct's `from_int`: `before[i] + 1` on a `Mod<P>` (R04.4.28).
    pub(super) fn int_beside(&mut self, op: BinOp, l: TExpr, r: TExpr) -> (TExpr, TExpr) {
        if !matches!(op, BinOp::Add | BinOp::Sub | BinOp::Mul) {
            return (l, r);
        }
        let (lt, rt) = (self.shallow(&l.ty), self.shallow(&r.ty));
        let int = |t: &Ty| *t == Ty::Int || t.is_int_range();
        let takes = |t: &Ty| {
            int_conversion(self.rows, self.impls(), t).is_some()
                && (self.op_rhs(op, t)).is_some_and(|rhs| self.shallow(&rhs) == *t)
        };
        if int(&lt) && takes(&rt) {
            (self.coerce(l, &rt, Why::Beside(r.span)), r)
        } else if int(&rt) && takes(&lt) {
            let beside = Why::Beside(l.span);
            (l, self.coerce(r, &lt, beside))
        } else {
            (l, r)
        }
    }

    /// The rows from or into a number: a domain position, `I128`, a `U64` or `F64` literal.
    pub(super) fn number_row(
        &mut self,
        have: &Ty,
        e: TExpr,
        want_s: &Ty,
        _: Want,
    ) -> Result<TExpr, Box<TExpr>> {
        let span = e.span;
        let int = *have == Ty::Int || have.is_int_range();
        let to = |kind, ty| TExpr { kind, ty, span };
        // An anonymous range's position is its `Int` (R04.3.4).
        if let (Ty::Dom(d), Ty::Int) = (have, want_s) {
            if self.sticky.domains[d].anonymous() {
                self.took(Row::PositionInt, have, want_s);
                return Ok(self.position_int(e));
            }
        }
        // An integer literal is that position of an integer domain (R04.2.18); an anonymous
        // range takes any `Int`, checked (R04.3.4).
        if let (Ty::Int, Ty::Dom(d)) = (have, want_s) {
            if (matches!(e.kind, TK::Int(_) | TK::Neg(_)) || self.sticky.domains[d].anonymous()) {
                self.took(Row::IntPosition, have, want_s);
                return Ok(self.position(want_s.clone(), e, CheckKind::Domain));
            }
        }
        // An `Int` where an `I128` is expected widens to it.
        if int && *want_s == Ty::I128 {
            self.took(Row::Wide, have, want_s);
            return Ok(to(TK::ToI128(Box::new(e)), Ty::I128));
        }
        // An integer literal in a `U64` slot is that `U64`: its bits.
        if *have == Ty::Int && *want_s == Ty::U64 && matches!(e.kind, TK::Int(_)) {
            self.took(Row::U64Lit, have, want_s);
            return Ok(to(TK::ToU64(Box::new(e)), Ty::U64));
        }
        // An integer literal where an `F64` is expected is that `F64`, if it holds it.
        if let (Ty::Int, Ty::F64, &TK::Int(i)) = (have, want_s, &e.kind) {
            self.took(Row::F64Lit, have, want_s);
            if i as f64 as i128 != i128::from(i) {
                let text = format!("`F64` cannot hold {i} exactly: write `F64({i})`");
                let msg = Msg::verdict(cpl_diag::codes::TYPE_MISMATCH, text);
                self.err(span, msg);
            }
            return Ok(to(TK::Float((i as f64).to_bits()), Ty::F64));
        }
        Err(Box::new(e))
    }
    /// A value with already-proven cells can move without a walk only when its
    /// storage is identical. Keep array keys invariant and never widen a mut loan.
    fn subrange_cells(&self, have: &Ty, want: &Ty) -> bool {
        use cpl_ty::ty::IntCell;
        let (Ty::Struct(h, hs, a), Ty::Struct(w, ws, b)) = (have, want) else {
            return false;
        };
        if h != w || a != b || hs == ws {
            return false;
        }
        let (Some((Ty::Range(lo, hi), keys)), Some((Ty::Range(min, max), other))) =
            (hs.split_last(), ws.split_last())
        else {
            return false;
        };
        let list = keys.is_empty() && Some(*h) == self.role_structs.role_struct(Role::List);
        let array = keys.len() == 1 && Some(*h) == self.array_id();
        (list || array) && keys == other && IntCell::fits_unchanged((*lo, *hi), (*min, *max))
    }

    /// The rows between range types: loads widen, stores check (R03.1.4, R04.4.24).
    pub(super) fn range_row(
        &mut self,
        have: &Ty,
        e: TExpr,
        want_s: &Ty,
        _: Want,
    ) -> Result<TExpr, Box<TExpr>> {
        let int = *have == Ty::Int || have.is_int_range();
        if have.is_int_range() && *want_s == Ty::Int {
            self.took(Row::RangeLoad, have, want_s);
            return Ok(TExpr { ty: Ty::Int, ..e });
        }
        if let (Ty::RangeOf(a), Ty::RangeOf(b)) = (have, want_s) {
            if a == b {
                self.took(Row::SameRange, have, want_s);
                return Ok(e);
            }
        }
        if let (Ty::Range(a, b), Ty::Range(lo, hi)) = (have, want_s) {
            if lo <= a && b <= hi {
                self.took(Row::SubRange, have, want_s);
                return Ok(TExpr {
                    ty: want_s.clone(),
                    ..e
                });
            }
        }
        if self.subrange_cells(have, want_s) {
            self.took(Row::SubRangeCells, have, want_s);
            // A call keeps its declared result, including the original bounds.
            // Widen only the read of that result, just as for a named place.
            let mut setup = Vec::new();
            let mut read = if matches!(e.kind, TK::Var(_) | TK::Field(..) | TK::Slot(..)) {
                e
            } else {
                self.hold(e, "$cells", &mut setup)
            };
            read.ty = want_s.clone();
            if setup.is_empty() {
                return Ok(read);
            }
            return Ok(TExpr {
                span: read.span,
                ty: read.ty.clone(),
                kind: TK::Block(setup, Some(Box::new(read))),
            });
        }
        let known = |s: &mut Self, lo, hi| {
            let params = s.b.decl.map_or(&[][..], |f| s.facts.value_params(f));
            super::unify::ends_known(lo, hi, |t| s.shallow(t), params)
        };
        let store = if let Ty::RangeEnds { lo, hi, .. } = want_s {
            int && known(self, lo, hi)
        } else {
            int && matches!(want_s, Ty::RangeTo(..) | Ty::RangeOf(_) | Ty::Range(..))
        };
        if !store {
            return Err(Box::new(e));
        }
        self.took(Row::RangeStore, have, want_s);
        Ok(match want_s {
            Ty::RangeTo(d, m, lo, k) => self.range_to_store(e, d, *m, (*lo, *k), want_s),
            Ty::RangeOf(r) => self.range_of_store(e, r, want_s),
            Ty::RangeEnds { lo, hi, inclusive } => {
                self.range_ends_store(e, (lo, hi, *inclusive), want_s)
            }
            Ty::Range(lo, hi) => self.range_store(e, *lo, *hi, want_s),
            other => unreachable!("a store into {other:?}"),
        })
    }
    /// The rows between fns, tuples and structs, and a read through a view or `@coerce` fn.
    pub(super) fn shape_row(
        &mut self,
        have: &Ty,
        e: TExpr,
        want_s: &Ty,
        want: Want,
    ) -> Result<TExpr, Box<TExpr>> {
        // A tuple's parts are held to their types one by one (R03.1.4).
        if let (Ty::Struct(a, hs, _), Ty::Struct(b, ws, _)) = (have, want_s) {
            if a == b
                && hs != ws
                && self.is_tuple(*a)
                && self.int_parts(want_s).is_some_and(|w| w != *want_s)
            {
                self.took(Row::Parts, have, want_s);
                return Ok(self.held_parts(e, want_s, want.why));
            }
        }
        if let (Ty::Clo(c), Ty::Fn(ps, r, set)) = (have, want_s) {
            self.took(Row::CloFn, have, want_s);
            // A variable holding a fn item has no receiver or evaluation to repeat.
            if let (CloRef::Item(f), TK::Var(_)) = (&**c, &e.kind) {
                if let Some(adapter) = self.forward_item(f, ps.len(), want_s, e.span) {
                    return Ok(self.coerce(adapter, want_s, want.why));
                }
            }
            return Ok(self.clo_into_fn(e, c, (ps, r, set), want_s));
        }
        if let (Ty::Fn(p1, r1, s1), Ty::Fn(p2, r2, s2)) = (have, want_s) {
            self.took(Row::FnFn, have, want_s);
            return Ok(self.fn_into_fn(e, have, (p1, r1, s1), (p2, r2, s2), want_s));
        }
        // Widen function fields to include all functions the slot allows.
        if let (Ty::Struct(d1, t1, s1), Ty::Struct(d2, t2, s2)) = (have, want_s) {
            if d1 == d2
                && s1.iter().zip(s2).any(|(a, b)| {
                    let (a, b) = (self.shallow_set(a), self.shallow_set(b));
                    a != b
                        && (self.b.mode.joining || !matches!(a, SetTy::Var(_)))
                        && matches!(b, SetTy::Var(_) | SetTy::Param(_) | SetTy::Global(..))
                })
            {
                self.took(Row::WidenSets, have, want_s);
                return Ok(self.widen_struct(e, have, *d1, (t1, s1), (t2, s2), want_s));
            }
        }
        let e = match self.read_parts(e, have, want_s) {
            Ok(v) => return Ok(v),
            Err(e) => *e,
        };
        let Some((f, viewed)) = self.view_as(have, want_s) else {
            return self.read_row(have, e, want_s, want);
        };
        self.took(Row::Read, have, want_s);
        Ok(self.read_view(f, &viewed, e, want))
    }
    /// Convert a constructor's fields before building the value. Projecting
    /// them out of an intermediate struct would copy every heap field.
    /// Named arguments and defaults can leave bindings around the constructor.
    pub(super) fn coerce_constructor(&mut self, e: &mut TExpr, want: &Ty) -> bool {
        if let TK::Block(_, Some(result)) = &mut e.kind {
            if !self.coerce_constructor(result, want) {
                return false;
            }
        } else if let TK::Struct(parts) = &mut e.kind {
            let Ty::Struct(decl, tys, sets) = want else {
                return false;
            };
            let to = Subst { tys, sets };
            let fields = &self.items.s(*decl).fields;
            if parts.len() != fields.len() {
                return false;
            }
            *parts = std::mem::take(parts)
                .into_iter()
                .zip(fields)
                .map(|(part, (_, ty))| self.coerce(part, &to.ty(ty), Why::Checked))
                .collect();
        } else {
            return false;
        }
        e.ty = want.clone();
        true
    }

    /// The row `coerce` takes from `have` to `want`, with its rule, at `check=trace`.
    pub(super) fn took(&self, row: Row, have: &Ty, want: &Ty) {
        let log = self.body_log();
        let rule = (COERCIONS.iter())
            .find(|(r, _)| *r == row)
            .map_or("", |(_, rule)| rule);
        cpl_base::ev!(
            log,
            Check,
            Trace,
            "coerce.row",
            row = format!("{row:?}"),
            rule = rule,
            have = self.show(have),
            want = self.show(want)
        );
    }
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
            Some(v) => self.b.env.let_ranges.get(&v).copied(),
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

#[cfg(test)]
mod tests {
    use super::*;

    fn order(row: Row) -> usize {
        COERCIONS.iter().position(|(r, _)| *r == row).unwrap()
    }

    #[test]
    fn rows_meet_only_where_listed_and_the_earlier_decides() {
        let rows: Vec<Row> = COERCIONS.iter().map(|(r, _)| *r).collect();
        let mut met = Vec::new();
        for (i, a) in rows.iter().enumerate() {
            for b in &rows[i + 1..] {
                let meet = (a.shapes().iter())
                    .any(|(h, w)| (b.shapes().iter()).any(|(h2, w2)| h.meets(*h2) && w.meets(*w2)));
                if meet {
                    met.push((*a, *b));
                }
            }
        }
        let unlisted: Vec<_> = met.iter().filter(|p| !OVERLAPS.contains(p)).collect();
        let stale: Vec<_> = OVERLAPS.iter().filter(|p| !met.contains(p)).collect();
        assert!(
            unlisted.is_empty(),
            "rows that meet with no listed order: {unlisted:?}"
        );
        assert!(
            stale.is_empty(),
            "listed overlaps whose rows no longer meet: {stale:?}"
        );
        for (a, b) in OVERLAPS {
            assert!(
                order(*a) < order(*b),
                "{a:?} must come before {b:?} in COERCIONS"
            );
        }
    }
}
