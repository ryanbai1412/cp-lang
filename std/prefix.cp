//! Prefix sums, prefix/suffix monoid folds, and offline difference arrays.
//!
//! start: `Prefix`, `scan`, `Diff`, `prefix_fold`, `SweepAdd`
//! example: `Prefix<Int>([3, 1, 4]).cut(3) == 8`
//!
//! Call `Prefix(a)` on a `[D]T`, `[R, C]T`, or `List<T>` to build static prefix sums in \(O(n)\) or
//! \(O(r \cdot c)\), then answer any `.fold(...)`, `.cut(k)` or `.prefix(...)` query in \(O(1)\).
//! Use `Diff<D, T>()` or `Diff<R, C, T>()` for \(O(1)\) offline range/rectangle adds and \(O(n)\) /
//! \(O(r \cdot c)\) `finish()`.
use std.algebra.{Monoid, FromOp, Folds, Summand}
use std.range.{Len, RingRange, ends, first_true}
use std.ranges.range_of
use std.raw.{check_key, check_range}
use std.seq.Indexed

/// Build the running folds of `self`, including the empty prefix at the first cut.
///
/// Omit `from` or pass `from: None` to start with the operation's identity (`0` for `+`,
/// `1` for `*`). With `from: 10`, the empty prefix is `10` and each step builds on it.
/// For `[3, 1, 4]`, the sums at the four cuts are then `10, 13, 14, 18`.
///
/// For a custom operation, pass a `Monoid` or implement [`Folds`].
/// With `let pre = a.scan(f)`, `pre[c]` folds everything left of cut `c`,
/// and `pre[v]` folds through position `v`.
/// The scan combines the running result on the left with each new element on the right.
/// Use `self.rev.scan(f)` for suffixes on the same cuts.
///
///     let pre = a.scan(+)
///     let suf = a.rev.scan(+)
///     pre[r.r] - pre[r.l]          // sum over range r, also pre.fold(r)
///     pre[v.l] + a[v] + suf[v.r]   // whole sum split at position v
///
/// `prefix`, `all` and `first_*` read stored folds. With `+`, `fold`, `suffix` and `cyclic_sum`
/// use differences of prefixes, so the starting value cancels. These queries trap for other
/// operations. For range minima use a `SparseTable` or `SegTree`.
///
/// cost: \(O(n)\) calls of `f`; \(O(n)\) space
/// empty: `let e: List<Int> = []; e.scan(+).prefix(0) == 0 and e.scan(+, from: 10).prefix(0) == 10`
/// order: from the first to the last cut of the input keys
/// traps: for noncontiguous keys or if `f` traps
/// example: `[3, 1, 4].scan(+).prefix(2) == 4`
/// example: `[3, 1, 4].scan(+).fold(1..=2) == 5`
/// example: `[2, 3].scan(*, from: None).prefix(0) == 1`
/// example: `let p = [3, 1, 4].scan(+, from: 10); (p.prefix(0), p.prefix(2), p.all) == (10, 14, 18)`
@lint(
    prefix_totals_list,
    from: "var p = [0]\nfor x in self:\n    p.push(p.last! + x)",
    to: "let p = self.scan(+)",
)
@lint(
    hand_rolled_prefix_sum,
    from: "for x in xs:\n    acc += x\n    out.push(acc)",
    advice: "let out = xs.scan(+)",
    holes: "xs, acc, out",
)
@lint(
    hand_rolled_prefix_sum,
    from: "for i in r:\n    acc += xs[i]\n    out[i] = acc",
    advice: "let out = xs.scan(+)",
    holes: "r, xs, acc, out",
)
@lint(
    hand_rolled_prefix_sum,
    from: "for i in r:\n    acc += xs[i]\n    out.push(acc)",
    advice: "let out = xs.scan(+)",
    holes: "r, xs, acc, out",
)
@lint(
    hand_rolled_prefix_sum,
    from: "for x in xs:\n    out.push(out.last! + x)",
    advice: "let out = xs.scan(+)",
    holes: "xs, out",
)
@lint(
    hand_rolled_prefix_sum,
    from: "for x in xs:\n    out.push(out[out.len - 1] + x)",
    advice: "let out = xs.scan(+)",
    holes: "xs, out",
)
pub fn scan<D: Ordered, T, M: Folds<T>>(
    self: Indexed<D, T>,
    f: M,
    from: ?M.Acc = None,
) -> Prefix<D, M.Acc> where M.Acc: Clone =
    Prefix<D, M.Acc>.of_scan(self, f, from)

/// Fill direction for an append-only `Prefix.filling(...)` table.
///
/// example: `var f = Prefix<Int>.filling(3, order: FillOrder.Reverse); f.set(2, 5); f.set(1, 2); f.fold(1..3) == 7`
pub enum FillOrder = Forward | Reverse

/// Append-only 1-D prefix/suffix sum table returned by `Prefix<D, T>.filling(...)`.
///
/// example: `domain V = 0..2; var f = Prefix<V, Int>.filling(); f.set(0, 4); f.set(1, 6); f.fold(0..2) == 10`
pub struct FillPrefix<D: Ordered, T: Add + Sub + Zero>:
    p: [D.cuts]T
    pub rev: Bool
    pub var next: Int

    /// Write the next cell in fill order (`D.first..=D.last` for `Forward`, reverse for `Reverse`).
    ///
    /// Each position is written exactly once, in fill order; the table tracks the next position
    /// it expects.
    ///
    /// cost: \(O(1)\)
    /// traps: when `i` is not the next position in fill order (out of order, repeated, or after
    /// every position is written)
    /// example: `domain D = 0..3; var f = Prefix<D, Int>.filling(); f.set(0, 5); f.set(1, 7); f.prefix(2) == 12`
    pub fn set(mut self, i: D, x: T):
        let in_order = i.ord == next
        assert in_order
        if rev:
            p[i.l] = x + p[i.r]
            next -= 1
        else:
            p[i.r] = p[i.l] + x
            next += 1

    /// The sum of everything left of the cut `b`; zero at the first cut.
    ///
    /// cost: \(O(1)\)
    /// traps: when a position left of `b` is not yet written (with `Reverse`, every position left
    /// of `b` is written last)
    /// example: `domain D = 0..3; var f = Prefix<D, Int>.filling(); f.set(0, 5); f.set(1, 7); f.prefix(1) == 5`
    /// example: `domain D = 0..3; var f = Prefix<D, Int>.filling(); f.prefix(0) == 0`
    pub fn prefix(self, b: Cut<D>) -> lends T:
        if b.ord == 0: return T.zero
        let in_filled = if rev: next < 0 else: b.ord <= next
        assert in_filled
        return if rev: self.p[D.cuts.nth(0)] - self.p[b] else: self.p[b]

    /// `f[c]`: the same as `prefix(c)`, as on a built `Prefix`; at a position `v`, `f[v]` is the
    /// sum through `v`, the same as `f[v.r]` (R07.1.6).
    ///
    /// cost: \(O(1)\)
    /// traps: when a position left of `c` is not yet written
    /// example: `domain D = 0..3; var f = Prefix<D, Int>.filling(); f.set(0, 5); f.set(1, 7); f[D(1)] == 12`
    pub fn at(self, c: Cut<D>) -> lends T = self.prefix(c)

    /// The fold through position `v`: of the cells up to `v`, or from `v` on for a `Reverse`
    /// fill, as a built `Prefix` reads `pre[v]`.
    ///
    /// cost: \(O(1)\)
    /// traps: R0401 when a cell it folds is not yet written
    /// example: `domain V = 0..2; var f = Prefix<V, Int>.filling(); f.set(V(0), 3); f.through(V(0)) == 3`
    pub fn through(self, v: D) -> lends T:
        if rev:
            let in_filled = v.ord > next
            assert in_filled
            return self.p[v.l]
        self.prefix(v.r)

    /// The sum of the first `k` positions, whatever `D`'s base: `prefix` at the cut `k` positions
    /// in. An `Int` index `f[k]` is an error (E0320); this is how a count reads the table.
    ///
    /// cost: \(O(1)\)
    /// traps: when `k` is not in `0..=D.count`, or a position among the first `k` is not yet written
    /// example: `domain D = 1..=3; var f = Prefix<D, Int>.filling(); f.set(1, 5); f.set(2, 7); f.cut(2) == 12`
    pub fn cut(self, k: Int) -> lends T = self.prefix(D.cuts.nth(k))

    /// The sum of `a[i]` for `i` in `r`, or `0` when `r` is empty.
    ///
    /// cost: \(O(1)\)
    /// empty: `domain D = 0..3; var f = Prefix<D, Int>.filling(); f.set(0, 5); f.fold(2..2) == 0`
    /// traps: when `r` is non-empty and contains a position not yet written
    /// example: `domain D = 0..3; var f = Prefix<D, Int>.filling(); f.set(0, 5); f.set(1, 7); f.fold(0..2) == 12`
    /// example: `domain D = 0..3; var f = Prefix<D, Int>.filling(order: FillOrder.Reverse); f.set(2, 4); f.set(1, 6); f.fold(1..) == 10`
    pub fn fold(self, r: Range<D>) -> T:
        if r.is_empty: return T.zero
        if rev:
            let in_filled = r.l.ord > next
            assert in_filled
            return self.p[r.l] - self.p[r.r]
        self.prefix(r.r) - self.prefix(r.l)

/// Prefix sums over a domain `D`, a 2-D grid `(R, C)`, or a `List<T>`, of `Int`s,
/// `F64`s, `Mod`s, or anything else with `+`, `-` and a zero.
/// Construct statically with `Prefix(a)` in \(O(\lvert D \rvert)\) / \(O(\lvert R \rvert \cdot \lvert C \rvert)\) / \(O(a.\mathit{len})\), or incrementally
/// with `Prefix<...>.filling(order: FillOrder.Forward | FillOrder.Reverse)` and \(O(1)\) `.set(...)`
/// in fill order; `.fold(...)` and `.prefix(...)` are \(O(1)\) over the already-filled prefix or suffix.
/// On `a: [R, C]T`, `Prefix(a)` is the 2-D `Prefix<R, C, T>`, folding rectangles with
/// `fold(rows, cols)`; it is never a 1-D table over the cells.
///
/// example: `let p = Prefix([3, 1, 4, 1]); p.fold(1..3) == 5`
///
/// example: `domain V = 0..3; let a: [V]Int = [2, 4, 6]; Prefix(a).fold(1..3) == 10`
@was(Prefix1, Prefix2, PrefixN)
@word(prefix)
pub struct Prefix<D: Ordered, T>:
    p: List<T>
    first_cut: Cut<D>
    sums: Bool
    rises: Bool
    back: Bool

    /// The number of cuts, including the initial fold.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `[3, 1, 4].scan(+).len == 4`
    @get pub fn len(self) -> Int = p.len

    /// The actual cuts covered by this scan, including its initial fold.
    ///
    /// cost: \(O(1)\)
    /// example: `[3, 1, 4].scan(+).cuts.len == 4`
    @get pub fn cuts(self) -> Range<Cut<D>> =
        range_of(first_cut.ord, first_cut.ord + p.len, 1)
    /// Build 1-D prefix sums over the contiguous keys of `a`; `Prefix(a)` calls it.
    ///
    /// cost: \(O(n)\) time and space for \(n\) cells
    /// empty: `domain D = 0..0; let p = Prefix<D, Int>([D] v => 1); p.all == 0 and p.fold(..) == 0`
    /// traps: for noncontiguous keys
    /// example: `domain D = 0..3; let p = Prefix<D, Int>([D] v => 1 + Int(v)); p.all == 6`
    pub fn new<S: Summand>(a: Indexed<D, S>) -> Prefix<D, S.Sum> where S.Sum: Add:
        let keys = a.keys
        check_range(keys.contiguous)
        let start = keys.start
        var p = List.filled(a.len + 1, S.none)
        var rises = true
        for (i, value) in a.items:
            let x = value.widen()
            if falls(S.none, x): rises = false
            let k = i.ord - start.ord
            p[k + 1] = p[k] + x
        Prefix(p, start, true, rises, false)

    /// Create an append-only 1-D prefix/suffix sum table filled via `.set(i, x)` in `order`.
    ///
    /// `Forward` writes `D.first` to `D.last` and answers queries over the written prefix;
    /// `Reverse` writes `D.last` to `D.first` and answers queries over the written suffix.
    ///
    /// cost: \(O(\lvert D \rvert)\) time and space
    /// traps: never
    /// example: `domain D = 0..3; var f = Prefix<D, Int>.filling(); f.set(0, 2); f.fold(0..1) == 2`
    pub fn filling(
        order: FillOrder = FillOrder.Forward
    ) -> FillPrefix<D, T> where T: Add + Sub + Zero:
        let rev = order == FillOrder.Reverse
        let p: [D.cuts]T = T.zero
        FillPrefix(p, rev, if rev: D.count - 1 else: 0)

    /// The sum of everything left of the cut `b`: zero at the first cut, `all` at the last.
    ///
    /// cost: \(O(1)\)
    /// traps: on a suffix table (`a.rev.scan(f)`) with `f` other than `+`, which subtracts
    /// example: `domain D = 0..3; let p = Prefix<D, Int>([D] v => 1 + Int(v)); p.prefix(2) == 3`
    /// example: `domain D = 0..3; let p = Prefix<D, Int>([D] v => 1 + Int(v)); p.prefix(0) == 0`
    /// trap: `domain D = 0..3; let a = [D] d => d.ord + 2; a.rev.scan(max).prefix(D(1).l)`
    @lint(
        hand_rolled_prefix_sum,
        from: "var p: [K]Int = 0\nfor c in D:\n    p[c.r] = p[c.l] + xs[c]",
        to: "let p = Prefix(xs)",
        reads: "p[b] -> p.prefix(b)",
        holes: "K, D, xs",
    )
    @lint(
        hand_rolled_prefix_sum,
        from: "var p: [K]Int = 0\nfor c in D:\n    p[c.r] = p[c.l] + e",
        to: "let p = Prefix([D] c => e)",
        reads: "p[b] -> p.prefix(b)",
        holes: "K, D, e",
    )
    @lint(
        hand_rolled_prefix_sum,
        from: "for c in D:\n    p[c.r] = p[c.l] + e",
        advice: "let p = Prefix([D] c => e)",
        holes: "D, p, e",
    )
    pub fn prefix(self, b: Cut<D>) -> lends T:
        if back:
            assert sums, "a range read subtracts prefix folds, which is only right for a `scan(+)` table"
            if T: Sub:
                return self.all - self.at(b)
        self.at(b)

    /// The prefix table of `a` under `f`, the table `a.scan(f)` returns; it is built in place, so
    /// scan returns it without a copy.
    ///
    /// cost: \(O(n)\) calls of `f`; \(O(n)\) space
    /// empty: `domain D = 0..0; let a: [D]Int = [D] v => 1; Prefix<D, Int>.of_scan(a, +, None).all == 0`
    /// traps: for noncontiguous keys or if `f` traps
    /// example: `domain D = 0..3; let a: [D]Int = [3, 1, 4]; Prefix<D, Int>.of_scan(a, +, None).all == 8`
    pub fn of_scan<S, M: Folds<S>>(
        a: Indexed<D, S>,
        f: M,
        from: ?M.Acc,
    ) -> Prefix<D, M.Acc> where M.Acc: Clone:
        let m = f.acc_monoid()
        let keys = a.keys
        check_range(keys.contiguous)
        let start = keys.start
        var p = List.filled(keys.len + 1, from ?? m.id)
        var acc = from ?? m.id
        var rises = true
        var forward = true
        for (i, x) in a.items:
            let next = m.op(acc, f.into_acc(x))
            if falls(acc, next): rises = false
            acc = next
            let c = a.cut_after(i)
            if c != i.r: forward = false
            p[c.ord - start.ord] = acc.clone()
        Prefix(p, start, forward and f.folds_sum(), forward and rises, not forward)

    /// The suffix table of `a` under `f`, the table `a.rev.scan(f)` returns.
    ///
    /// cost: \(O(n)\) calls of `f`; \(O(n)\) space
    /// empty: `domain D = 0..0; let a: [D]Int = [D] v => 1; Prefix<D, Int>.of_rev_scan(a, +, None).all == 0 and Prefix<D, Int>.of_rev_scan(a, +, Some(10)).all == 10`
    /// traps: for noncontiguous keys or if `f` traps
    /// example: `domain D = 0..3; let a: [D]Int = [3, 1, 4]; Prefix<D, Int>.of_rev_scan(a, +, None).all == 8`
    pub fn of_rev_scan<S, M: Folds<S>>(
        a: Indexed<D, S>,
        f: M,
        from: ?M.Acc,
    ) -> Prefix<D, M.Acc> where M.Acc: Clone:
        let m = f.acc_monoid()
        let keys = a.keys
        check_range(keys.contiguous)
        let start = keys.start
        var p = List.filled(keys.len + 1, from ?? m.id)
        var acc = from ?? m.id
        var forward = true
        for i in keys.rev:
            acc = m.op(f.into_acc(a[i]), acc)
            let c = a.cut_before(i)
            if c != i.l: forward = false
            p[c.ord - start.ord] = acc.clone()
        Prefix(p, start, forward and f.folds_sum(), false, true)

    /// The sum of `a[i]` for `i` in `r`, or `0` when `r` is empty: `prefix(r.r) - prefix(r.l)`.
    ///
    /// cost: \(O(1)\)
    /// empty: `domain D = 0..3; let p = Prefix<D, Int>([D] v => 1 + Int(v)); p.fold(2..2) == 0`
    /// traps: on a table from `scan(f)` with `f` other than `+`
    /// example: `domain D = 0..3; let p = Prefix<D, Int>([D] v => 1 + Int(v)); p.fold(1..=2) == 5`
    /// trap: `[3, 1, 4].scan(min).fold(1..3)`
    @lint(
        sliding_sum_by_hand,
        from: "cur += a[i] - a[i - k]",
        advice: "Prefix(a).fold(i + 1 - k..i + 1)",
        holes: "cur, a, i, k",
    )
    pub fn fold(self, r: Range<D>) -> T where T: Sub + Zero:
        assert sums, "a range read subtracts prefix folds, which is only right for a `scan(+)` table"
        if r.is_empty: return T.zero
        self.between(r.l, r.r)

    fn between(self, l: Cut<D>, r: Cut<D>) -> T where T: Sub = if back: self.at(l) - self.at(r)
        else: self.at(r) - self.at(l)

    /// The sum over a wrapping run of positions, e.g. `a.ring.span(i, k)`: the part from `r.start`
    /// to `D.last` plus the part from `D.first` to `r.end` when it wraps.
    ///
    /// cost: \(O(1)\)
    /// empty: `domain D = 0..3; let a: [D]Int = [D] v => 1 + Int(v); Prefix<D, Int>(a).cyclic_sum(a.ring.span(2, 0)) == 0`
    /// traps: on a table from `scan(f)` with `f` other than `+`
    /// example: `domain D = 0..3; let a: [D]Int = [D] v => 1 + Int(v); Prefix<D, Int>(a).cyclic_sum(a.ring.span(2, 2)) == 4`
    pub fn cyclic_sum(self, r: RingRange<D>) -> T where T: Add + Sub + Zero:
        assert sums, "a range read subtracts prefix folds, which is only right for a `scan(+)` table"
        if r.len == 0: return T.zero
        let (s, e) = (r.start, r.end)
        if s.ord <= e.ord: return self.between(s.l, e.r)
        self.between(s.l, self.cuts.nth(p.len - 1)) + self.between(first_cut, e.r)

    /// `p[c]`: the sum of everything left of cut `c`, the same as `prefix(c)`.
    ///
    /// At a position `v`, `p[v]` is the sum through `v`, the same as `p[v.r]` (R07.1.6). A count reads by
    /// `cut(k)` (decision 507). On a suffix table (`a.rev.scan(f)`), `p[c]` folds everything right of `c`.
    ///
    /// cost: \(O(1)\)
    /// traps: when the cut is outside the input window
    /// example: `domain D = 0..3; let p = Prefix<D, Int>([D] v => 1 + Int(v)); p[D(1)] == 3`
    pub fn at(self, c: Cut<D>) -> lends T = self.p[c.ord - first_cut.ord]

    /// The running fold at position `v`: through `v` from the start, or from `v` to the end on a
    /// suffix table (`a.rev.scan(f)`). It is what walking the table yields at `v`.
    ///
    /// cost: \(O(1)\)
    /// traps: when the position is outside the input window
    /// example: `domain D = 0..3; let p = Prefix<D, Int>([D] v => 1 + Int(v)); p.through(D(1)) == 3`
    pub fn through(self, v: D) -> lends T:
        let i = v.ord - first_cut.ord
        check_key(0 <= i and i < p.len - 1)
        p[if back: i else: i + 1]

    /// The fold of the first `k` positions, whatever `D`'s base: the value at the cut `k`
    /// positions in, the identity at `0` and `all` at the input length.
    ///
    /// An `Int` index `pre[k]` is an
    /// error (E0320, decision 507): a count reads the table here, a typed cut or position by `[]`.
    ///
    /// cost: \(O(1)\)
    /// traps: when `k` is outside `0..self.len`
    /// example: `[5, -3, -2].scan(+).cut(1) == 5`
    /// example: `[5, -3, -2].scan(+).cut(3) == 0`
    /// example: `domain D = 1..=3; let p: [D]Int = [4, 1, 2]; p.scan(max).cut(2) == 4`
    @lint(
        hand_rolled_prefix_sum,
        from: "var p = List.filled(xs.len + 1, 0)\nfor i in 0..xs.len:\n    p[i + 1] = p[i] + xs[i]",
        to: "let p = Prefix(xs)",
        reads: "p[k] -> p.cut(k)",
        holes: "xs",
    )
    @lint(
        hand_rolled_prefix_sum,
        from: "var p: [0..=xs.len]Int = 0\nfor i in 0..xs.len:\n    p[i + 1] = p[i] + xs[i]",
        to: "let p = Prefix(xs)",
        reads: "p[k] -> p.cut(k)",
        holes: "xs",
    )
    @lint(
        hand_rolled_prefix_sum,
        from: "var p = List.filled(n + 1, 0)\nfor i in 0..n:\n    p[i + 1] = p[i] + e",
        to: "let p = Prefix([e for i in 0..n])",
        reads: "p[k] -> p.cut(k)",
        holes: "n, e",
    )
    @lint(
        hand_rolled_prefix_sum,
        from: "var p: [0..=n]Int = 0\nfor i in 0..n:\n    p[i + 1] = p[i] + e",
        to: "let p = Prefix([e for i in 0..n])",
        reads: "p[k] -> p.cut(k)",
        holes: "n, e",
    )
    @lint(
        hand_rolled_prefix_sum,
        from: "for i in r:\n    p[i + 1] = p[i] + e",
        advice: "let p = Prefix([e for i in r])",
        holes: "r, p, e",
    )
    @lint(
        hand_rolled_prefix_sum,
        from: "for i in r:\n    p[i] = p[i - 1] + e",
        advice: "let p = Prefix([e for i in r])",
        holes: "r, p, e",
    )
    pub fn cut(self, k: Int) -> lends T = self.p[k]

    /// The sum of everything right of the cut `b`: `all - prefix(b)`, zero at the last cut.
    ///
    /// cost: \(O(1)\)
    /// traps: on a table from `scan(f)` with `f` other than `+`
    /// example: `domain D = 0..3; let p = Prefix<D, Int>([D] v => 1 + Int(v)); p.suffix(1) == 5`
    /// trap: `[3, 1, 4].scan(max).suffix(1)`
    pub fn suffix(self, b: Cut<D>) -> lends T where T: Sub:
        if back: return self.at(b)
        assert sums, "a range read subtracts prefix folds, which is only right for a `scan(+)` table"
        self.all - self.at(b)

    /// The whole fold, including the starting value: `prefix` at the last cut or `suffix`
    /// at the first cut for a reverse scan. On an empty domain this is the starting value.
    ///
    /// cost: \(O(1)\)
    /// empty: `domain D = 0..0; Prefix<D, Int>([D] v => 1).all == 0`
    /// traps: never
    /// example: `domain D = 0..3; let p = Prefix<D, Int>([D] v => 1 + Int(v)); p.all == 6`
    @get pub fn all(self) -> lends T:
        self.p[if back: 0 else: self.p.len - 1]

    /// The first cut `b` with `prefix(b) >= target`, or `None` when even `all` is smaller.
    ///
    /// A binary search over the cuts, which needs `prefix` non-decreasing, so every element must be
    /// non-negative; the table records at build time whether that holds. A `target` at or below
    /// zero gives the first cut.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// empty: `let e: List<Int> = []; let p = e.scan(+); Int(p.first_ge(0)!) == 0 and p.first_ge(1) == None`
    /// ties: `Int([2, 0, 0, 3].scan(+).first_ge(2)!) == 1`
    /// traps: when some element is negative
    /// example: `Int([2, 0, 3].scan(+).first_ge(2)!) == 1`
    /// example: `[2, 0, 3].scan(+).first_ge(6) == None`
    pub fn first_ge(self, target: T) -> ?Cut<D> where T: Ord:
        assert not back, "a suffix table falls left to right; search a forward `scan(+)` instead"
        assert rises, "this binary search needs the prefix never to fall, so no element may be negative"
        if self.all < target: return None
        let end = self.p.len - 1
        let pos = (0..end).first_true(mid => self.p[mid] >= target) ?? end
        Some(self.cuts.nth(pos))

    /// The first cut `b` with `prefix(b) > target`, or `None` when `all <= target`.
    ///
    /// The same search as `first_ge`, with the same non-negative requirement.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// empty: `let e: List<Int> = []; let p = e.scan(+); Int(p.first_gt(-1)!) == 0 and p.first_gt(0) == None`
    /// ties: `Int([2, 0, 3].scan(+).first_gt(1)!) == 1`
    /// traps: when some element is negative
    /// example: `Int([2, 0, 3].scan(+).first_gt(2)!) == 3`
    /// example: `[2, 0, 3].scan(+).first_gt(5) == None`
    pub fn first_gt(self, target: T) -> ?Cut<D> where T: Ord:
        assert not back, "a suffix table falls left to right; search a forward `scan(+)` instead"
        assert rises, "this binary search needs the prefix never to fall, so no element may be negative"
        if self.all <= target: return None
        let end = self.p.len - 1
        let pos = (0..end).first_true(mid => self.p[mid] > target) ?? end
        Some(self.cuts.nth(pos))

/// The append-only 2-D prefix/suffix sum table returned by `Prefix<R, C, T>.filling(...)`.
///
/// example: `domain R = 0..2; domain C = 0..2; var f = Prefix<R, C, Int>.filling(); f.set(0, 0, 7); f.prefix(1, 1) == 7`
pub struct FillPrefix<R: Ordered, C: Ordered, T: Add + Sub + Zero>:
    p: [R.cuts, C.cuts]T
    pub rev: Bool
    pub var next: Int

    /// Write the next cell in row-major fill order (top-left to bottom-right for `Forward`,
    /// bottom-right to top-left for `Reverse`).
    ///
    /// cost: \(O(1)\)
    /// traps: when `(r, c)` is not the next cell in fill order
    /// example: `domain R = 0..2; domain C = 0..2; var f = Prefix<R, C, Int>.filling(); f.set(0, 0, 1); f.set(0, 1, 2); f.prefix(1, 2) == 3`
    pub fn set(mut self, r: R, c: C, x: T):
        let in_order = r.ord * C.count + c.ord == next
        assert in_order
        if rev:
            p[r.l, c.l] = x + p[r.r, c.l] + p[r.l, c.r] - p[r.r, c.r]
            next -= 1
        else:
            p[r.r, c.r] = p[r.l, c.r] + p[r.r, c.l] - p[r.l, c.l] + x
            next += 1

    /// The sum of everything above row cut `r` and left of column cut `c`; zero when
    /// either cut is the first.
    ///
    /// cost: \(O(1)\)
    /// traps: when that rectangle is non-empty and holds a cell not yet written
    /// example: `domain R = 0..2; domain C = 0..2; var f = Prefix<R, C, Int>.filling(); f.set(0, 0, 1); f.set(0, 1, 2); f.set(1, 0, 3); f.prefix(2, 1) == 4`
    pub fn prefix(self, r: Cut<R>, c: Cut<C>) -> lends T:
        if r.ord == 0 or c.ord == 0: return T.zero
        let in_filled = if rev: next < 0 else: (r.ord - 1) * C.count + (c.ord - 1) < next
        assert in_filled
        let r0 = R.cuts.nth(0)
        let c0 = C.cuts.nth(0)
        return if rev:
            self.p[r0, c0] - self.p[r, c0] - self.p[r0, c] + self.p[r, c]
        else:
            self.p[r, c]

    /// The sum of `a[r, c]` over `rows` by `cols`, or `0` when either range is empty.
    ///
    /// With `Forward` the rectangle is readable once its bottom-right cell is written; with
    /// `Reverse`, once its top-left cell is.
    ///
    /// cost: \(O(1)\)
    /// empty: `domain R = 0..2; domain C = 0..2; var f = Prefix<R, C, Int>.filling(); f.set(0, 0, 1); f.fold(0..=1, 1..1) == 0 and f.fold(1..1, 0..=1) == 0`
    /// traps: when the rectangle is non-empty and holds a cell not yet written
    /// example: `domain R = 0..2; domain C = 0..2; var f = Prefix<R, C, Int>.filling(); f.set(0, 0, 1); f.set(0, 1, 2); f.set(1, 0, 3); f.fold(0..=1, 0..=0) == 4`
    /// example: `domain R = 0..2; domain C = 0..2; var f = Prefix<R, C, Int>.filling(order: FillOrder.Reverse); f.set(1, 1, 5); f.set(1, 0, 6); f.fold(1..=1, 0..=1) == 11`
    pub fn fold(self, rows: Range<R>, cols: Range<C>) -> T:
        if rows.is_empty or cols.is_empty: return T.zero
        if rev:
            let in_filled = rows.l.ord * C.count + cols.l.ord > next
            assert in_filled
            return self.p[rows.l, cols.l] -
                self.p[rows.r, cols.l] -
                self.p[rows.l, cols.r] +
                self.p[rows.r, cols.r]
        self.prefix(rows.r, cols.r) -
            self.prefix(rows.l, cols.r) -
            self.prefix(rows.r, cols.l) +
            self.prefix(rows.l, cols.l)

/// 2-D prefix sums `Prefix<R, C, T>`, built by `Prefix(a)` or `Prefix<R, C, T>.filling(...)`.
///
/// example: `domain R = 0..2; domain C = 0..2; let p = Prefix<R, C, Int>([R, C] (r, c) => 1 + 2 * r.ord + c.ord); p.fold(0..2, 0..2) == 10`
pub struct Prefix<R: Ordered, C: Ordered, T: Add + Sub + Zero>:
    p: [R.cuts, C.cuts]T

    /// Build 2-D prefix sums over `a: [R, C]T`; `Prefix(a)` on a grid calls it.
    ///
    /// cost: \(O(\lvert R \rvert \cdot \lvert C \rvert)\) time and space
    /// empty: `domain R = 0..0; domain C = 0..3; let p = Prefix<R, C, Int>([R, C] (r, c) => 1); p.fold(0..0, 0..=2) == 0`
    /// traps: never
    /// example: `domain R = 0..2; domain C = 0..3; let p = Prefix<R, C, Int>([R, C] (r, c) => 1 + 3 * Int(r) + Int(c)); p.fold(0..=1, 0..=2) == 21`
    pub fn new(a: [R, C]T) -> Prefix<R, C, T>:
        var p: [R.cuts, C.cuts]T = T.zero
        for r in R:
            for c in C:
                p[r.r, c.r] = p[r.l, c.r] + p[r.r, c.l] - p[r.l, c.l] + a[r, c]
        Prefix<R, C, T>(p)

    /// Create an append-only 2-D prefix/suffix sum table filled via `.set(r, c, x)` in row-major
    /// `order`.
    ///
    /// cost: \(O(\lvert R \rvert \cdot \lvert C \rvert)\) time and space
    /// traps: never
    /// example: `domain R = 0..2; domain C = 0..2; var f = Prefix<R, C, Int>.filling(); f.set(0, 0, 7); f.fold(0..=0, 0..=0) == 7`
    pub fn filling(order: FillOrder = FillOrder.Forward) -> FillPrefix<R, C, T>:
        let rev = order == FillOrder.Reverse
        let p: [R.cuts, C.cuts]T = T.zero
        FillPrefix<R, C, T>(p, rev, if rev: R.count * C.count - 1 else: 0)

    /// The sum of everything above row cut `r` and left of column cut `c`; zero when
    /// either cut is the first.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain R = 0..2; domain C = 0..3; let p = Prefix<R, C, Int>([R, C] (r, c) => 1 + 3 * Int(r) + Int(c)); p.prefix(1, 2) == 3`
    /// example: `domain R = 0..2; domain C = 0..3; let p = Prefix<R, C, Int>([R, C] (r, c) => 1 + 3 * Int(r) + Int(c)); p.prefix(0, 3) == 0`
    @lint(
        hand_rolled_prefix_sum,
        from: "for i in R:\n    for j in C:\n        p[i.r, j.r] = p[i.l, j.r] + p[i.r, j.l] - p[i.l, j.l] + e",
        advice: "let p = Prefix([R, C] (i, j) => e)",
        holes: "R, C, p, e",
    )
    @lint(
        hand_rolled_prefix_sum,
        from: "for i in 0..n:\n    for j in 0..m:\n        p[i + 1, j + 1] = p[i, j + 1] + p[i + 1, j] - p[i, j] + e",
        advice: "let p = Prefix([[e for j in 0..m] for i in 0..n])",
        holes: "n, m, p, e",
    )
    pub fn prefix(self, r: Cut<R>, c: Cut<C>) -> lends T = self.p[r, c]

    /// The sum of `a[r, c]` over `rows` by `cols`, or `0` when either range is empty, by
    /// inclusion-exclusion over the four corner cuts.
    ///
    /// cost: \(O(1)\)
    /// empty: `domain R = 0..2; domain C = 0..3; let p = Prefix<R, C, Int>([R, C] (r, c) => 1); p.fold(0..=1, 2..2) == 0 and p.fold(1..1, 0..=2) == 0`
    /// traps: never
    /// example: `domain R = 0..2; domain C = 0..3; let p = Prefix<R, C, Int>([R, C] (r, c) => 1 + 3 * Int(r) + Int(c)); p.fold(0..=1, 1..=2) == 16`
    pub fn fold(self, rows: Range<R>, cols: Range<C>) -> T:
        self.p[rows.r, cols.r] -
            self.p[rows.l, cols.r] -
            self.p[rows.r, cols.l] +
            self.p[rows.l, cols.l]

/// The append-only list prefix/suffix sum table returned by `Prefix<T>.filling(n, ...)`.
///
/// example: `var f = Prefix<Int>.filling(2); f.set(0, 7); f.cut(1) == 7`
pub struct FillPrefix<T: Add + Sub + Zero>:
    p: List<T>
    pub rev: Bool
    pub var next: Int

    /// Write index `i` in fill order (`0..n` for `Forward`, `(0..n).rev` for `Reverse`).
    ///
    /// cost: \(O(1)\)
    /// traps: when `i` is not the next index in fill order (including any `i` outside `0..n`)
    /// example: `var f = Prefix<Int>.filling(3); f.set(0, 3); f.set(1, 1); f.cut(2) == 4`
    pub fn set(mut self, i: Int, x: T):
        let in_order = i == next
        assert in_order
        if rev:
            p[i] = x + p[i + 1]
            next -= 1
        else:
            p[i + 1] = p[i] + x
            next += 1

    /// The sum of the first `k` values; zero for `k == 0`.
    ///
    /// cost: \(O(1)\)
    /// traps: when `k` is not in `0..=n`, or one of the first `k` values is not yet written
    /// example: `var f = Prefix<Int>.filling(3); f.set(0, 3); f.set(1, 1); f.cut(1) == 3`
    pub fn cut(self, k: Int) -> lends T:
        if k == 0: return T.zero
        let in_filled = if rev: next < 0 else: k <= next
        assert in_filled
        return if rev: self.p[0] - self.p[k] else: self.p[k]

    /// The sum of `a[i]` for `i` in `r`, or zero when `r` is empty.
    ///
    /// cost: \(O(1)\)
    /// empty: `var f = Prefix<Int>.filling(3); f.fold(7..7) == 0`
    /// traps: when `r` is non-empty and reaches outside `0..n` or holds an index not yet written
    /// example: `var f = Prefix<Int>.filling(3, order: FillOrder.Reverse); f.set(2, 4); f.set(1, 1); f.fold(1..3) == 5`
    pub fn fold(self, r: Range<Int>) -> T:
        let (lo, hi) = (Int(r.start), Int(r.end))
        if lo >= hi: return T.zero
        if rev:
            let in_filled = lo > next
            assert in_filled
            return self.p[lo] - self.p[hi]
        self.cut(hi) - self.cut(lo)

/// List prefix sums `Prefix<T>`, built by `Prefix(a)` or `Prefix<T>.filling(n, ...)`.
///
/// example: `Prefix<Int>([1, 2, 4]).cut(2) == 3`
pub struct Prefix<T: Add + Sub + Zero>:
    p: List<T>

    /// Build 1-D prefix sums over `a: List<T>`; `Prefix(a)` on a list calls it.
    ///
    /// cost: \(O(a.\mathit{len})\) time and space
    /// empty: `let p = Prefix<Int>([]); p.cut(0) == 0 and p.fold(0..0) == 0`
    /// traps: never
    /// example: `Prefix<Int>([3, 1, 4]).cut(3) == 8`
    pub fn new(a: List<T>) -> Prefix<T>:
        var p = List.filled(a.len + 1, T.zero)
        for i in 0..a.len:
            p[i + 1] = p[i] + a[i]
        Prefix<T>(p)

    /// Create an append-only 1-D prefix/suffix sum table of length `n`, filled via `.set(i, x)`
    /// in `order`.
    ///
    /// cost: \(O(n)\) time and space
    /// traps: when `n < 0` or `n >= 2^31`
    /// example: `var f = Prefix<Int>.filling(2); f.set(0, 9); f.fold(0..1) == 9`
    pub fn filling(n: Len, order: FillOrder = FillOrder.Forward) -> FillPrefix<T>:
        assert n >= 0
        let rev = order == FillOrder.Reverse
        FillPrefix<T>(List.filled(n + 1, T.zero), rev, if rev: n - 1 else: 0)

    /// The sum of the first `k` values; zero for `k == 0`.
    ///
    /// cost: \(O(1)\)
    /// traps: when `k` is not in `0..=n`
    /// example: `Prefix<Int>([3, 1, 4]).cut(2) == 4`
    /// example: `Prefix<Int>([3, 1, 4]).cut(0) == 0`
    @was(prefix)
    pub fn cut(self, k: Int) -> lends T = self.p[k]

    /// The sum of `a[i]` for `i` in `r`, or zero when `r` is empty.
    ///
    /// cost: \(O(1)\)
    /// empty: `Prefix<Int>([3, 1, 4]).fold(7..7) == 0`
    /// traps: when `r` is non-empty and reaches outside `0..n`
    /// example: `Prefix<Int>([3, 1, 4]).fold(1..3) == 5`
    /// example: `Prefix<Int>([3, 1, 4]).fold(2..2) == 0`
    pub fn fold(self, r: Range<Int>) -> T:
        let (lo, hi) = (Int(r.start), Int(r.end))
        if lo >= hi: return T.zero
        self.p[hi] - self.p[lo]

    /// The sum of every value: `cut(n)`, zero for an empty list.
    ///
    /// cost: \(O(1)\)
    /// empty: `Prefix<Int>([]).all == 0`
    /// traps: never
    /// example: `Prefix<Int>([3, 1, 4]).all == 8`
    @get pub fn all(self) -> lends T = self.p.last!

/// Prefix monoid folds of `a`, indexed by `Cut<D>`: `p[b]` is the fold of `..b`,
/// with `p[D.cuts.nth(0)] == m.id`. \(O(n)\).
///
/// The fold runs left to right, `p[c.next] == op(p[c], a[c.r])`, so `op` need not be
/// commutative or invertible.
///
/// cost: \(O(n)\) calls of `op`; \(O(n)\) space
/// empty: `let e: List<Int> = []; let p = prefix_fold(*, e); p.len == 1 and p[0] == 1`
/// order: keyed by `D.cuts`, left to right
/// traps: never (beyond what `op` traps on)
/// example: `prefix_fold(*, [2, 3, 4])[2] == 6`
/// example: `prefix_fold(*, [2, 3, 4])[0] == 1`
pub fn prefix_fold<D: Ordered, T, M: Folds<T>>(op: M, a: [D]T) -> [D.cuts]M.Acc where M.Acc: Clone:
    let m = op.acc_monoid()
    var p: [D.cuts]M.Acc = m.id
    var acc = m.id
    for i in D:
        acc = m.op(acc, op.into_acc(a[i]))
        p[i.r] = acc.clone()
    p

/// Whether `next` comes before `prev`, for a type with an order; never otherwise.
fn falls<A>(prev: A, next: A) -> Bool:
    if A: Ord:
        return next < prev
    false

/// Offline difference array: `Diff<D, T>()` for 1-D ranges or `Diff<R, C, T>()` for 2-D grids.
/// \(O(1)\) range/rectangle `add`, \(O(\lvert D \rvert)\) or \(O(\lvert R \rvert \cdot \lvert C \rvert)\) `finish`.
///
/// example: `domain D = 0..4; var d = Diff<D, Int>(); d.add(1..3, 5); d.add(2..=3, 1); [d.finish()[v] for v in D] == [0, 5, 6, 1]`
///
/// example: `domain D = 0..4; var a = Diff<D, Int>(); a.add(1..3, 5); a.finish()[D(2)] == 5`
@was(Diff1, Diff2)
pub struct Diff<D: Ordered, T: Add + Sub + Zero>:
    d: [D.cuts]T

    /// Create an all-zero 1-D difference array over `D`.
    ///
    /// cost: \(O(\lvert D \rvert)\) time and space
    /// traps: never
    /// example: `domain D = 0..3; Diff<D, Int>().finish()[D(1)] == 0`
    pub fn new() -> Diff<D, T>:
        let d: [D.cuts]T = T.zero
        Diff(d)

    /// Add `x` to every position in `r`; an empty `r` changes nothing.
    ///
    /// cost: \(O(1)\)
    /// empty: `domain D = 0..3; var d = Diff<D, Int>(); d.add(1..1, 5); [d.finish()[v] for v in D] == [0, 0, 0]`
    /// traps: never
    /// example: `domain D = 0..4; var d = Diff<D, Int>(); d.add(1..3, 5); d.add(2..=3, 1); [d.finish()[v] for v in D] == [0, 5, 6, 1]`
    pub fn add(mut self, r: Range<D>, x: T):
        if r.is_empty: return
        d[r.l] += x
        d[r.r] -= x

    /// The accumulated values across `D`: each position's total of the `add`s covering it. The
    /// structure is unchanged and can take more `add`s.
    ///
    /// cost: \(O(\lvert D \rvert)\) time and space
    /// empty: `domain D = 0..0; Diff<D, Int>().finish().len == 0`
    /// order: keyed by `D`
    /// traps: never
    /// example: `domain D = 0..3; var d = Diff<D, Int>(); d.add(0..=1, 2); d.finish()[D(1)] == 2 and d.finish()[D(2)] == 0`
    pub fn finish(self) -> [D]T where T: Clone:
        var out: [D]T = T.zero
        var cur = T.zero
        for i in D:
            cur = cur + d[i.l]
            out[i] = cur.clone()
        out

/// The 2-D difference array `Diff<R, C, T>`: \(O(1)\) rectangle `add`, \(O(\lvert R \rvert \cdot \lvert C \rvert)\) `finish`.
///
/// example: `domain R = 0..2; domain C = 0..2; var d = Diff<R, C, Int>(); d.add(0..2, 1..2, 3); d.finish()[R(1), C(1)] == 3`
pub struct Diff<R: Ordered, C: Ordered, T: Add + Sub + Zero>:
    d: [R.cuts, C.cuts]T

    /// Create an all-zero 2-D difference array over `(R, C)`.
    ///
    /// cost: \(O(\lvert R \rvert \cdot \lvert C \rvert)\) time and space
    /// traps: never
    /// example: `domain R = 0..2; domain C = 0..2; Diff<R, C, Int>().finish()[R(1), C(1)] == 0`
    pub fn new() -> Diff<R, C, T>:
        let d: [R.cuts, C.cuts]T = T.zero
        Diff<R, C, T>(d)

    /// Add `x` to every cell in `rows` by `cols`; an empty side changes nothing.
    ///
    /// cost: \(O(1)\)
    /// empty: `domain R = 0..2; domain C = 0..2; var d = Diff<R, C, Int>(); d.add(0..=1, 1..1, 3); d.add(1..1, 0..=1, 3); let g = d.finish(); [g[r, c] for r in R, c in C] == [0, 0, 0, 0]`
    /// traps: never
    /// example: `domain R = 0..2; domain C = 0..3; var d = Diff<R, C, Int>(); d.add(0..=1, 1..=2, 3); d.finish()[R(1), C(2)] == 3 and d.finish()[R(0), C(0)] == 0`
    pub fn add(mut self, rows: Range<R>, cols: Range<C>, x: T):
        if rows.is_empty or cols.is_empty: return
        d[rows.l, cols.l] += x
        d[rows.l, cols.r] -= x
        d[rows.r, cols.l] -= x
        d[rows.r, cols.r] += x

    /// The accumulated grid across `(R, C)`: each cell's total of the `add`s covering it. The
    /// structure is unchanged and can take more `add`s.
    ///
    /// cost: \(O(\lvert R \rvert \cdot \lvert C \rvert)\) time and space
    /// empty: `domain R = 0..0; domain C = 0..2; Diff<R, C, Int>().finish().len == 0`
    /// order: keyed by `(R, C)`, row-major
    /// traps: never
    /// example: `domain R = 0..2; domain C = 0..2; var d = Diff<R, C, Int>(); d.add(1..=1, 0..=1, 4); d.add(0..=1, 1..=1, 1); d.finish()[R(1), C(1)] == 5`
    pub fn finish(self) -> [R, C]T where T: Clone:
        var p: [R.cuts, C.cuts]T = T.zero
        var out: [R, C]T = T.zero
        for r in R:
            for c in C:
                let v = p[r.l, c.r] + p[r.r, c.l] - p[r.l, c.l] + d[r.l, c.l]
                p[r.r, c.r] = v.clone()
                out[r, c] = v
        out

/// Online sweep-line difference accumulator: schedule future range adds in \(O(1)\) and advance a
/// cursor through `D` in `order` in \(O(1)\) per position. \(O(\lvert D \rvert)\) space.
///
/// example: `domain D = 0..3; var s = SweepAdd<D, Int>(); s.advance(D(0)) == 0`
pub struct SweepAdd<D: Ordered, T: Add + Sub + Zero>:
    d: [D.cuts]T
    var cur: T
    pub rev: Bool

    /// Create an all-zero online sweep accumulator in `order` (`Forward` or `Reverse`), with no
    /// position advanced yet.
    ///
    /// cost: \(O(\lvert D \rvert)\) time and space
    /// traps: never
    /// example: `domain D = 0..3; var s = SweepAdd<D, Int>(); s.advance(0) == 0`
    pub fn new(order: FillOrder = FillOrder.Forward) -> SweepAdd<D, T>:
        let d: [D.cuts]T = T.zero
        SweepAdd(d, T.zero, order == FillOrder.Reverse)

    /// Schedule `+x` across `r`, which must start at or ahead of the current sweep cursor: no
    /// position of `r` may have been advanced past already. An empty `r` changes nothing.
    ///
    /// cost: \(O(1)\)
    /// empty: `domain D = 0..4; var s = SweepAdd<D, Int>(); s.add(1..1, 5); let a = s.advance(0); let b = s.advance(1); a == 0 and b == 0`
    /// traps: when `r` is non-empty and holds a position already advanced to
    /// example: `domain D = 0..4; var s = SweepAdd<D, Int>(); s.add(1..=2, 5); let a = s.advance(0); let b = s.advance(1); a == 0 and b == 5`
    pub fn add(mut self, r: Range<D>, x: T):
        if r.is_empty: return
        if rev:
            d[r.r] += x
            d[r.l] -= x
        else:
            d[r.l] += x
            d[r.r] -= x

    /// Advance the cursor to `i`, the next position in fill order, and return the accumulated
    /// value there: the total of every scheduled `add` covering `i`.
    ///
    /// cost: \(O(1)\)
    /// traps: when `i` is not the next position in fill order
    /// example: `domain D = 0..3; var s = SweepAdd<D, Int>(order: FillOrder.Reverse); s.add(1..=2, 4); let a = s.advance(2); s.add(0..=1, 1); let b = s.advance(1); a == 4 and b == 5`
    pub fn advance(mut self, i: D) -> T where T: Clone:
        cur += (if rev: d[i.r] else: d[i.l])
        cur.clone()

    /// The accumulated value at the most recently advanced position, as `advance` returned it.
    ///
    /// cost: \(O(1)\)
    /// traps: when no position has been advanced yet
    /// example: `domain D = 0..3; var s = SweepAdd<D, Int>(); s.add(0..=0, 7); s.advance(0); s.current == 7`
    @get pub fn current(self) -> lends T:
        cur

/// \(O(\lvert D \rvert)\) space. Second-order offline difference array for arithmetic-progression range adds:
/// \(O(1)\) `add_arith`, \(O(\lvert D \rvert)\) `finish`.
///
/// example: `domain D = 0..4; var a = ArithDiff<D, Int>(); a.add_arith(0..4, 1, 2); a.finish()[D(3)] == 7`
pub struct ArithDiff<D: Ordered, T: Add + Sub + Mul<Int> + Zero>:
    d: [D.cuts]T
    e: [D.cuts]T

    /// Create an all-zero second-order difference array over `D`.
    ///
    /// cost: \(O(\lvert D \rvert)\) time and space
    /// traps: never
    /// example: `domain D = 0..3; ArithDiff<D, Int>().finish()[D(2)] == 0`
    pub fn new() -> ArithDiff<D, T>:
        let d: [D.cuts]T = T.zero
        let e: [D.cuts]T = T.zero
        ArithDiff(d, e)

    /// Add `start + step * (i.ord - r.start.ord)` to every position `i` in `r`: `start` at the
    /// first position of `r`, growing by `step` per position. An empty `r` changes nothing.
    ///
    /// cost: \(O(1)\)
    /// empty: `domain D = 0..3; var d = ArithDiff<D, Int>(); d.add_arith(1..1, 10, 2); [d.finish()[v] for v in D] == [0, 0, 0]`
    /// traps: never
    /// example: `domain D = 0..5; var d = ArithDiff<D, Int>(); d.add_arith(1..=3, 10, 2); [d.finish()[v] for v in D] == [0, 10, 12, 14, 0]`
    pub fn add_arith(mut self, r: Range<D>, start: T, step: T):
        if r.is_empty: return
        d[r.l] += start
        e[r.l] += step
        d[r.r] -= (start + step * r.len)
        e[r.r] -= step

    /// Add a constant `x` to every position in `r`: `add_arith(r, x, 0)`.
    ///
    /// cost: \(O(1)\)
    /// empty: `domain D = 0..3; var d = ArithDiff<D, Int>(); d.add(2..2, 1); [d.finish()[v] for v in D] == [0, 0, 0]`
    /// traps: never
    /// example: `domain D = 0..5; var d = ArithDiff<D, Int>(); d.add_arith(1..=3, 10, 2); d.add(0..2, 1); [d.finish()[v] for v in D] == [1, 11, 12, 14, 0]`
    pub fn add(mut self, r: Range<D>, x: T):
        if r.is_empty: return
        d[r.l] += x
        d[r.r] -= x

    /// The accumulated values across `D`. The structure is unchanged and can take more adds.
    ///
    /// cost: \(O(\lvert D \rvert)\) time and space
    /// empty: `domain D = 0..0; ArithDiff<D, Int>().finish().len == 0`
    /// order: keyed by `D`
    /// traps: never
    /// example: `domain D = 0..3; var d = ArithDiff<D, Int>(); d.add_arith(0..=2, 1, 1); [d.finish()[v] for v in D] == [1, 2, 3]`
    pub fn finish(self) -> [D]T:
        var out: [D]T = T.zero
        var val = T.zero
        var s = T.zero
        for i in D:
            s = s + e[i.l]
            val = val + d[i.l]
            out[i] = val
            val = out[i] + s
        out

impl<D: Ordered, T: Show> Show for Prefix<D, T>:
    fn show(q): "{q.p}"

impl<D: Ordered, T: Add + Sub + Zero + Show + Clone> Show for Diff<D, T>:
    /// The values `finish` would return now, in key order, space-separated.
    ///
    /// example: `domain D = 0..4; var d = Diff<D, Int>(); d.add(D(1)..D(3), 5); "{d}" == "0 5 5 0"`
    fn show(x): "{x.finish()}"

impl<D: Ordered, T: Add + Sub + Mul<Int> + Zero + Show> Show for ArithDiff<D, T>:
    /// The values `finish` would return now, in key order, space-separated.
    ///
    /// example: `domain D = 0..4; var d = ArithDiff<D, Int>(); d.add_arith(D(1)..=D(3), 1, 2); "{d}" == "0 1 3 5"`
    fn show(x): "{x.finish()}"

@test
fn one_d_sums_match_brute():
    domain V = 1..=9
    let a = [V] _ => rand(-20, 20)
    let p = Prefix<V, Int>(a)
    for l in V.cuts:
        for r in V.cuts:
            if r < l: continue
            let want = [a[i] for i in V if l <= i.l and i.r <= r].sum()
            assert p.fold(l..r) == want
            assert p.prefix(r) - p.prefix(l) == want
    for i in V: assert p.fold(i..=i) == a[i]

@test
fn two_d_sums_match_brute():
    domain R = 0..4
    domain C = 1..=5
    let g = [R, C] (_, _) => rand(-9, 9)
    let p = Prefix<R, C, Int>(g)
    for r0 in R.cuts:
        for r1 in R.cuts:
            for c0 in C.cuts:
                for c1 in C.cuts:
                    if r1 < r0 or c1 < c0: continue
                    var want = 0
                    for r in R:
                        for c in C:
                            if r0 <= r.l and r.r <= r1 and c0 <= c.l and c.r <= c1: want += g[r, c]
                    assert p.fold(r0..r1, c0..c1) == want

@test
fn a_plain_range_and_list_take_plain_ints():
    let xs = [4, -1, 7, 0, 3]
    let p = Prefix<Int>(xs)
    for lo in 0..=5:
        for hi in lo..=5:
            let want = [xs[i] for i in lo..hi].sum()
            assert p.fold(lo..hi) == want
            assert p.cut(hi) - p.cut(lo) == want

@test
fn prefix_and_suffix_folds_cover_outside_ranges():
    domain V = 1..=8
    let a = [V] _ => rand(-15, 15)
    let pref = prefix_fold(max, a)
    let suff = Prefix<V, Int>.of_rev_scan(a, max, None)
    for l in V:
        for r in l..=V.last!:
            let range = l..=r
            let want = V.filter(i => i < l or i > r).map(i => a[i]).max() ?? Int.MIN
            assert max(pref[range.start], suff[range.end]) == want

@test
fn diff_1d_and_2d_match_brute():
    domain V = 1..=9
    var plain: [V]Int = 0
    var d1 = Diff<V, Int>()
    for _ in 0..40:
        let l = V.nth(rand(0, 8))
        let r = V.nth(rand(l.ord, 8))
        let x = rand(-7, 7)
        for i in l..=r: plain[i] += x
        d1.add(l..=r, x)
    d1.add(V(3)..V(3), 99)
    let got1 = d1.finish()
    for i in V: assert got1[i] == plain[i]

    domain R = 0..4
    domain C = 1..=5
    var g: [R, C]Int = 0
    var d2 = Diff<R, C, Int>()
    for _ in 0..40:
        let r1 = R.nth(rand(0, 3))
        let r2 = R.nth(rand(r1.ord, 3))
        let c1 = C.nth(rand(0, 4))
        let c2 = C.nth(rand(c1.ord, 4))
        let x = rand(-5, 5)
        for r in r1..=r2:
            for c in c1..=c2: g[r, c] += x
        d2.add(r1..=r2, c1..=c2, x)
    let got2 = d2.finish()
    for r in R:
        for c in C: assert got2[r, c] == g[r, c]

@test
fn filling_1d_forward_and_reverse_match_brute():
    domain V = 0..7
    let a = [V] _ => rand(-5, 5)
    var f = Prefix<V, Int>.filling()
    for i in V:
        f.set(i, a[i])
        assert f.prefix(i.r) == Prefix<V, Int>(a).prefix(i.r)
    var b = Prefix<V, Int>.filling(order: FillOrder.Reverse)
    for k in (0..7).rev:
        let i = V.nth(k)
        b.set(i, a[i])
        let want = [a[j] for j in i..=V.last!].sum()
        assert b.fold(i..=V.last!) == want
        assert b.fold(V.last!.r..V.last!.r) == 0

@test
fn filling_2d_forward_and_reverse_match_brute():
    domain R = 0..3
    domain C = 0..4
    let g = [R, C] (_, _) => rand(-5, 5)
    let full = Prefix<R, C, Int>(g)
    var f = Prefix<R, C, Int>.filling()
    for r in R:
        for c in C:
            f.set(r, c, g[r, c])
            assert f.prefix(r.r, c.r) == full.prefix(r.r, c.r)
    var b = Prefix<R, C, Int>.filling(order: FillOrder.Reverse)
    for rk in (0..3).rev:
        for ck in (0..4).rev:
            let (r, c) = (R.nth(rk), C.nth(ck))
            b.set(r, c, g[r, c])
            assert b.fold(r..=R.last!, c..=C.last!) == full.fold(r..=R.last!, c..=C.last!)
            assert b.fold(r..=R.last!, C.last!.r..C.last!.r) == 0
            assert b.fold(R.last!.r..R.last!.r, c..=C.last!) == 0

@test
fn filling_list_forward_and_reverse_match_brute():
    let xs = [rand(-5, 5) for _ in 0..8]
    let full = Prefix<Int>(xs)
    var f = Prefix<Int>.filling(8)
    for i in 0..8:
        f.set(i, xs[i])
        assert f.cut(i + 1) == full.cut(i + 1)
    var b = Prefix<Int>.filling(8, order: FillOrder.Reverse)
    for i in (0..8).rev:
        b.set(i, xs[i])
        assert b.fold(i..8) == full.fold(i..8)

@test
fn scan_folds_every_prefix():
    let p = [3, 1, 4, 1, 5].scan(+)
    assert [p.cut(i) for i in 0..=5] == [0, 3, 4, 8, 9, 14]
    let q = [3, 1, 4, 1, 5].scan(max, from: Int.MIN)
    assert [q.cut(i) for i in 1..=5] == [3, 3, 4, 4, 5]
    for _ in 0..50:
        let xs = [rand(-9, 9) for _ in 0..rand(1, 12)]
        let sums = xs.scan(+)
        for i in 0..=xs.len: assert sums.cut(i) == [xs[j] for j in 0..i].sum()
        for l in 0..=xs.len:
            for r in l..=xs.len: assert sums.fold(l..r) == [xs[j] for j in l..r].sum()

@test
fn suffix_scan_matches_right_to_left_fold():
    domain V = 1..=4
    let a = [V] i => [2, 3, 5, 7][i.ord]
    let sf = Prefix<V, Int>.of_rev_scan(a, *, None)
    assert [sf[c] for c in V.cuts] == [210, 105, 35, 7, 1]
    let p = a.scan(+)
    let sp = Prefix<V, Int>.of_rev_scan(a, +, None)
    for c in V.cuts: assert p.suffix(c) == sp[c]

@test
fn rev_scan_folds_every_suffix():
    domain V = 0..7
    let a = [V] _ => rand(-9, 9)
    let s = Prefix<V, Int>.of_rev_scan(a, +, None)
    let m = Prefix<V, Int>.of_rev_scan(a, max, None)
    assert s.all == [a[i] for i in V].sum()
    for c in V.cuts:
        let right = [a[i] for i in V if c <= i.l]
        assert s[c] == right.sum()
        assert s.suffix(c) == right.sum()
        assert s.prefix(c) == s.all - right.sum()
        assert m[c] == (right.max() ?? Monoid<Int>.of(max).id)
        for d in V.cuts:
            if d < c: continue
            assert s.fold(c..d) == [a[i] for i in V if c <= i.l and i.r <= d].sum()

impl<D: Ordered, T: Add + Sub + Zero + Show> Show for SweepAdd<D, T>:
    fn show(s) = "{s.current}"
