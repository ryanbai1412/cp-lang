//! `Range<D>`, the value `lo..hi by step` (R01.8.4), and the `[]` of a run of keys: `s[a..b]` is a
//! view of `s`, `r[a..b]` of a range a range again. Core re-exports `Range` and the `[]` fns, so no
//! module imports them. `std.range` has the algorithms over ranges.
//!
//! start: `Range`, `Range.rev`, `Range.take`, `Range.step`
//! example: `let r = 2..8 by 3; r.len == 2 and r[5] == 5`
use std.seq.{IndexGet, Keyed, Positional, Indexed, Slice, Seq, Bidir, Sized}
use std.raw.{check_key, check_range}
use std.ops.{By, Contains}
use std.show.{Fmt}
use std.range.{RealRange}
use std.math.{wrapping_add}

/// `lo..hi by step` as a value: `n` values from `lo`, `step` apart. It walks both ways, and its
/// `len`, `first` and `last` are O(1) (R01.8.4). `D` is the kind of its ends; `lo` and `by`
/// count in ordinals of `D`, which for `Int` are the integers themselves.
pub struct Range<D: Domain>:
    lo: Int
    hi: Int
    by: Int

    @get pub fn len(self) -> Int:
        Int(count_of(self))

    /// The cut before its first value, of a range walked forwards by one (R04.3.1).
    @get pub fn start(self) -> Cut<D> = Cut(lo)

    /// The cut after its last value, of a range walked forwards by one (R04.3.1).
    @get pub fn end(self) -> Cut<D> = Cut(Int(I128(lo) + count_of(self)))

    /// Whether it holds no position (R04.4.12).
    @get pub fn is_empty(self) -> Bool:
        by == 0

    @get pub fn first(self) -> ?D:
        if by == 0: None else: Some(D.nth(lo))

    @get pub fn last(self) -> ?D:
        if by == 0: None else: Some(D.nth(hi))

    /// The same values, last first.
    @get pub fn rev(self) -> Range<D>:
        Range(hi, lo, -by)

    pub fn each(self) -> yields D:
        if by != 0:
            var k = lo
            while k != hi:
                yield D.nth(k)
                // `hi` is `lo` plus a whole number of steps and `k` is short of it, so
                // `k + by` reaches at most `hi` and never wraps: every constructor here keeps
                // that, and the fields are this module's.
                k = k.wrapping_add(by)
            yield D.nth(hi)

    /// Without its first `k` values: a range again (R07.4.11).
    pub fn drop(self, k: Int = 1) -> Range<D>:
        assert k >= 0, "drop: a negative count"
        if I128(k) < count_of(self): Range(lo + k * by, hi, by)
        else: Range(hi + by, hi + by, 0)

    /// Every `k`-th value, from the first: a range again, so `(3..m).step(2).sum()` is O(1).
    pub fn step(self, k: 1..) -> Range<D>:
        assert k >= 1, "step(k) requires k >= 1"
        if by == 0: Range(lo, hi, by)
        else: Range(lo, Int(I128(lo) + (count_of(self) - I128(1)) / I128(k) * I128(k) * I128(by)), by * k)

    /// Its first `k` values: a range again (R07.4.11).
    pub fn take(self, k: Int) -> Range<D>:
        assert k >= 0, "take: a negative count"
        if k == 0: Range(lo, lo, 0)
        else:
            if I128(k) < count_of(self): Range(lo, lo + (k - 1) * by, by) else: Range(lo, hi, by)

/// The positions of `D` with ordinals `lo..hi`, which `D.piece(lo, hi)` is; empty when `lo` is
/// past `hi` (R04.4.29).
pub fn positions_of<D: Domain>(lo: Int, hi: Int) -> Range<D> =
    if hi <= lo: Range(lo, lo, 0) else: Range(lo, hi - 1, 1)

/// The type of a range's ends picks what `lo..hi` is (decision 456): `Range<D>` over a domain's
/// positions, `RealRange` over reals.
/// How many positions `r` holds, wide enough that an open range's count is held (R01.8.4).
fn count_of<D: Domain>(r: Range<D>) -> I128 =
    if r.by == 0: I128(0) else: (I128(r.hi) - I128(r.lo)) / I128(r.by) + I128(1)

/// Whether position `p` is one `r` reaches.
fn holds<D: Domain>(r: Range<D>, p: Int) -> Bool:
    if r.by == 0: false
    else:
        let d = I128(p) - I128(r.lo)
        d % I128(r.by) == I128(0) and I128(0) <= d / I128(r.by) and d / I128(r.by) < count_of(r)

/// The `n` positions of `k` from its `i`-th.
fn part<D: Domain>(k: Range<D>, i: Int, n: Int) -> Range<D>:
    let s = k.lo + i * k.by
    if n == 0: Range(s, s, 0) else: Range(s, s + (n - 1) * k.by, k.by)

@role(endpoint)
pub trait Endpoint:
    /// The struct `lo..hi` builds from two ends of this type.
    type Range

impl Endpoint for F64:
    type Range = RealRange

/// An end type with positions: every `lo..hi`, `lo..=hi` and `by` form of it is `T.span(..)`
/// (R01.8.4). `F64` has none, so its ranges are `Endpoint`'s two ends.
@role(discrete)
pub trait Discrete:
    /// The range `T.span` builds.
    type Range: Ends<Self>
    /// `lo..hi by by`, or `lo..=hi by by` when `through`; empty when `lo` is past `hi`.
    fn span(lo: Self, hi: Self, through: Bool, by: Int) -> Self.Range

impl<D: Domain> Discrete for D:
    type Range = Range<D>
    fn span(lo: D, hi: D, through: Bool, by: Int) -> Range<D>:
        assert by > 0, "a range's step is positive"
        let (a, b) = (lo.ord, hi.ord)
        if b < a or b == a and not through: Range(a, a, 0)
        else:
            let top = if through: b else: b - 1
            Range(a, Int(I128(top) - (I128(top) - I128(a)) % I128(by)), by)

/// A discrete range's first and last values, read without its `len`, which may trap (R01.8.4).
pub trait Ends<T>:
    @get fn first(self) -> ?T
    @get fn last(self) -> ?T
    @get fn is_empty(self) -> Bool

impl<D: Domain> Ends<D> for Range<D>:
    @get fn first(self) -> ?D = self.first
    @get fn last(self) -> ?D = self.last
    @get fn is_empty(self) -> Bool = self.is_empty

/// The ends of a `WideRange`: `U64` and `I128`, whose ranges run to their greatest value.
pub trait Wide: Ord + Show:
    /// `x + k * by`, for a value a range from `x` reaches.
    fn ahead(x: Self, k: Int, by: Int) -> Self
    /// How many steps of `by` (`by >= 1`) go from `lo` up to `last`, a value they reach, or
    /// `None` past `Int.MAX`.
    fn steps(lo: Self, last: Self, by: Int) -> ?Int
    /// The last of `from`, `from + by`, ... that does not pass `to`, for `to` not before `from`
    /// along `by`'s sign.
    fn reach(from: Self, to: Self, by: Int) -> Self
    /// A value `x + k * by` about halfway to `y`, which is at least two steps on.
    fn middle(x: Self, y: Self, by: Int) -> Self
    /// The value just below `x`, for `x` above the least.
    fn below(x: Self) -> Self

/// `lo..hi by step` over `U64` or `I128` ends (R01.8.4): it holds its last value, not one past
/// it, so `U64(0)..=U64(-1)` reaches `U64`'s greatest. `by` is negative walking down and `0`
/// when empty. Its `len` traps past `Int.MAX`; its walks, ends and searches never need it.
pub struct WideRange<T: Wide>:
    lo: T
    hi: T
    by: Int

    @get pub fn len(self) -> Int:
        if by == 0: return 0
        let n = steps_of(self) ?? Int.MAX
        assert n < Int.MAX, "range length overflow"
        n + 1

    /// Whether it holds no value.
    @get pub fn is_empty(self) -> Bool = by == 0

    @get pub fn first(self) -> ?T = if by == 0: None else: Some(lo)

    @get pub fn last(self) -> ?T = if by == 0: None else: Some(hi)

    /// The same values, last first.
    @get pub fn rev(self) -> WideRange<T> = WideRange(hi, lo, -by)

    pub fn each(self) -> yields T:
        if by != 0:
            var x = lo
            while x != hi:
                yield x
                x = T.ahead(x, 1, by)
            yield hi

    /// Every `k`-th value, from the first: a range again.
    pub fn step(self, k: 1..) -> WideRange<T>:
        assert k >= 1, "step(k) requires k >= 1"
        if by == 0: WideRange(lo, hi, by)
        else:
            assert (if by > 0: by else: -by) <= Int.MAX / k, "range step overflow"
            WideRange(lo, T.reach(lo, hi, by * k), by * k)

    /// The first value where `ok`, false then true along it, holds; `None` when it never does.
    /// \(O(\log n)\) calls of `ok` and no `len`, so `U64(0)..=U64(-1)` is searched whole.
    pub fn first_true(self, ok: T -> Bool) -> ?T:
        if by == 0 or not ok(hi): return None
        if ok(lo): return Some(lo)
        Some(flip_between(self, ok).1)

    /// The last value where `ok`, true then false along it, holds; `None` when it never does.
    pub fn last_true(self, ok: T -> Bool) -> ?T:
        if by == 0 or not ok(lo): return None
        if ok(hi): return Some(hi)
        Some(flip_between(self, x => not ok(x)).0)

/// How many steps go from `r`'s first value to its last; `None` past `Int.MAX`.
fn steps_of<T: Wide>(r: WideRange<T>) -> ?Int =
    if r.by > 0: T.steps(r.lo, r.hi, r.by) else: T.steps(r.hi, r.lo, -r.by)

/// For `ok` false at `r`'s first value and true at its last, the two neighbours it flips
/// between, found by halving the values between them.
fn flip_between<T: Wide>(r: WideRange<T>, ok: T -> Bool) -> (T, T):
    var (x, y) = (r.lo, r.hi)
    while T.ahead(x, 1, r.by) != y:
        let m = T.middle(x, y, r.by)
        if ok(m): y = m
        else: x = m
    (x, y)

impl Wide for U64:
    fn ahead(x: U64, k: Int, by: Int) -> U64 =
        if by >= 0: x + U64(k) * U64(by) else: x - U64(k) * U64(-by)
    fn steps(lo: U64, hi: U64, by: Int) -> ?Int:
        let d = (hi - lo) / U64(by)
        if d > U64(Int.MAX): None else: Some(Int(d))
    fn reach(from: U64, to: U64, by: Int) -> U64 =
        if by > 0: to - (to - from) % U64(by) else: to + (from - to) % U64(-by)
    fn middle(x: U64, y: U64, by: Int) -> U64 =
        if by > 0: x + (y - x) / U64(by) / U64(2) * U64(by)
        else: x - (x - y) / U64(-by) / U64(2) * U64(-by)
    fn below(x: U64) -> U64 = x - U64(1)

impl Wide for I128:
    fn ahead(x: I128, k: Int, by: Int) -> I128 = x + I128(k) * I128(by)
    fn steps(lo: I128, hi: I128, by: Int) -> ?Int:
        // `last - lo` passes `I128`'s greatest only past `2 ** 127`, and so many steps of an
        // `Int` are past `Int.MAX`.
        let max = (I128(1) << 126) - I128(1) + (I128(1) << 126)
        if lo < I128(0) and hi > max + lo: return None
        let d = (hi - lo) / I128(by)
        if d > I128(Int.MAX): None else: Some(Int(d))
    fn reach(from: I128, to: I128, by: Int) -> I128:
        // `to - from` may pass `I128`'s greatest, so the gap off the grid is taken by remainders.
        let b = I128(if by > 0: by else: -by)
        var m = (if by > 0: to % b - from % b else: from % b - to % b) % b
        if m < I128(0): m += b
        if by > 0: to - m else: to + m
    fn middle(x: I128, y: I128, by: Int) -> I128:
        // Halves first, so the gap cannot pass `I128`'s greatest; `y` is two steps on or more.
        let b = I128(if by > 0: by else: -by)
        let half = (if by > 0: y / I128(2) - x / I128(2) else: x / I128(2) - y / I128(2)) / b
        let n = if half == I128(0): I128(1) else: half
        if by > 0: x + n * b else: x - n * b
    fn below(x: I128) -> I128 = x - I128(1)

/// `U64` and `I128` ranges hold their ends as values, so `..=` reaches the greatest (R01.8.4).
fn wide_range<T: Wide>(lo: T, hi: T, through: Bool, by: Int) -> WideRange<T>:
    assert by > 0, "a range's step is positive"
    if hi < lo or hi == lo and not through: WideRange(lo, lo, 0)
    else: WideRange(lo, T.reach(lo, if through: hi else: T.below(hi), by), by)

impl Discrete for U64:
    type Range = WideRange<U64>
    fn span(lo: U64, hi: U64, through: Bool, by: Int) -> WideRange<U64> = wide_range(lo, hi, through, by)

impl Discrete for I128:
    type Range = WideRange<I128>
    fn span(lo: I128, hi: I128, through: Bool, by: Int) -> WideRange<I128> = wide_range(lo, hi, through, by)

impl<T: Wide> Ends<T> for WideRange<T>:
    @get fn first(self) -> ?T = self.first
    @get fn last(self) -> ?T = self.last
    @get fn is_empty(self) -> Bool = self.is_empty

impl<T: Wide> By<Int> for WideRange<T>:
    fn by(self, k: Int) -> WideRange<T> = self.step(k)

impl<T: Wide> Clone for WideRange<T>:
    fn clone(a) = WideRange(a.lo, a.hi, a.by)

impl<T: Wide> Seq<T> for WideRange<T>:
    fn iter(self) -> yields T:
        for x in self.each(): yield x

impl<T: Wide> Bidir<T> for WideRange<T>:
    fn iter_rev(self) -> yields T:
        for x in self.rev.each(): yield x

impl<T: Wide> Sized for WideRange<T>:
    @get fn len(self) -> Int = self.len

impl<T: Wide> Positional<T> for WideRange<T>:
    fn nth(self, k: Int) -> T:
        check_key(0 <= k and k < self.len)
        T.ahead(self.lo, k, self.by)

impl<T: Wide> Contains<T> for WideRange<T>:
    fn contains(self, x: T) -> Bool:
        if self.by == 0: false
        else:
            let (a, z) = if self.by > 0: (self.lo, self.hi) else: (self.hi, self.lo)
            a <= x and x <= z and T.reach(self.lo, x, self.by) == x

impl<T: Wide> Show for WideRange<T>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        if fmt.ends:
            if self.by != 0:
                self.lo.write_fmt(mut out, None, fmt)
                out.append("..=")
                self.hi.write_fmt(mut out, None, fmt)
                if self.by != 1:
                    out.append(" by ")
                    self.by.write_to(mut out, None)
        else:
            var first = true
            for x in self:
                if not first:
                    if let s = sep: out.append(s)
                    else: x.gap(mut out)
                x.write_fmt(mut out, None, fmt)
                first = false
    fn gap(self, mut out: Str):
        out.push('\n')

/// The same values in the same order, however they were written (R08.1.5).
impl<T: Wide> Eq for WideRange<T>:
    fn eq(a, b) = a.by == 0 and b.by == 0 or a.by == b.by and a.lo == b.lo and a.hi == b.hi

/// `r by k` is `r.step(k)`: every `k`-th value from its first, so `V by 2` and `r.rev by 3` are
/// ranges again (R01.8.4).
impl<D: Domain> By<Int> for Range<D>:
    fn by(self, k: Int) -> Range<D> = self.step(k)

impl<D: Domain> Clone for Range<D>:
    fn clone(a) = Range(a.lo, a.hi, a.by)

/// A range is keyed by its own values, so `(2..5)[3] == 3`, and has no source to lend (R07.2.15).
impl<D: Domain> Keyed<D, D> for Range<D>:
    fn items(self) -> yields (D, D):
        for x in self: yield (x, x)
impl<D: Domain> Positional<D> for Range<D>:
    fn nth(self, k: Int) -> D:
        check_key(0 <= k and I128(k) < count_of(self))
        D.nth(self.lo + k * self.by)
impl<D: Domain> IndexGet<D, D> for Range<D>:
    fn at(self, x: D) -> D:
        check_key(holds(self, x.ord))
        x
impl<D: Domain> Indexed<D, D> for Range<D>:
    @get fn keys(self) -> Range<D> = self
impl<D: Domain> Contains<D> for Range<D>:
    fn contains(self, x: D) -> Bool:
        holds(self, x.ord)
/// `s[r]`: the view of `s` over the keys in `r`, made in O(1); traps R0101 unless `r` is a run of
/// `s`'s keys (R07.4.6). An empty `r` is the empty view at its start.
@index pub fn slice<S: Indexed<D, T>, D: Domain, T>(self: S, r: Range<D>) -> Slice<S>:
    let (i, ok) = run_in(self.keys, r)
    check_key(ok)
    Slice(self, i, i + r.len)
/// `s[lo..]`, `s[..hi]`, `s[..=hi]` and `s[..]`: an end left out is that end of `s`'s keys; traps
/// R0101 unless the ends are keys of `s` in order, or its end (R07.4.6).
@index pub fn slice_ends<S: Indexed<D, T>, D: Domain, T>(self: S, lo: ?D, hi: ?D, through: Bool) -> Slice<S>:
    let (i, j, ok) = cut_ends(self.keys, lo, hi, through)
    check_key(ok)
    Slice(self, i, j)
/// `r[a..b]` of a range is the sub-range `a..b`, itself a range: a range is keyed by its own
/// values and has no source to view (R07.2.15). Traps R0001 unless `a..b` is a run of `r`'s keys.
@index pub fn sub_range<D: Domain>(self: Range<D>, r: Range<D>) -> Range<D>:
    let (i, ok) = run_in(self, r)
    check_range(ok)
    part(self, i, r.len)
/// `r[a..]`, `r[..b]`, `r[..=b]` and `r[..]` of a range: the sub-range between the ends, an end
/// left out being `r`'s. Traps R0001 unless the ends are keys of `r` in order, or its end.
@index pub fn sub_range_ends<D: Domain>(self: Range<D>, lo: ?D, hi: ?D, through: Bool) -> Range<D>:
    let (i, j, ok) = cut_ends(self, lo, hi, through)
    check_range(ok)
    part(self, i, j - i)
/// Where the run `r` starts in the keys `k`, and whether `r` is a run of them (R07.4.6).
fn run_in<D: Domain>(k: Range<D>, r: Range<D>) -> (Int, Bool):
    let b = if k.by == 0: 1 else: k.by
    let d = r.lo - k.lo
    let i = d / b
    (i, 0 <= d and d % b == 0 and i + r.len <= k.len and (r.len <= 1 or r.by == k.by))
/// The positions `i..j` in the keys `k` of the ends `lo` and `hi` (`hi` in when `through`), an end
/// left out being `k`'s, and whether they are keys of `k` in order, or its end (R07.4.6).
fn cut_ends<D: Domain>(k: Range<D>, lo: ?D, hi: ?D, through: Bool) -> (Int, Int, Bool):
    var ok = true
    var i = 0
    let b = if k.by == 0: 1 else: k.by
    var j = k.len
    if let x = lo:
        let d = x.ord - k.lo
        ok = 0 <= d and d % b == 0
        i = d / b
    if let y = hi:
        let d = y.ord - k.lo
        ok = ok and 0 <= d and d % b == 0
        j = d / b + (if through: 1 else: 0)
    (i, j, ok and i <= j and j <= k.len)

/// A range prints its values, one gap apart (R10.3); a trace shows its ends (Rtrace.8).
impl<D: Show> Show for Range<D>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        if fmt.ends:
            if self.by != 0:
                D.nth(self.lo).write_fmt(mut out, None, fmt)
                out.append("..=")
                D.nth(self.hi).write_fmt(mut out, None, fmt)
                if self.by != 1:
                    out.append(" by ")
                    self.by.write_to(mut out, None)
        else:
            var first = true
            for x in self:
                if not first:
                    if let s = sep: out.append(s)
                    else: x.gap(mut out)
                x.write_fmt(mut out, None, fmt)
                first = false
    fn gap(self, mut out: Str):
        out.push('\n')

/// The same positions in the same order, however they were written (R08.1.5).
impl<D: Domain> Eq for Range<D>:
    fn eq(a, b) = a.len == b.len and (a.len == 0 or a.first == b.first and (a.len == 1 or a.by == b.by))
