//! `Range<D>`, the value `lo..hi by step` (R01.8.4), and the `[]` of a run of keys: `s[a..b]` is a
//! view of `s`, `r[a..b]` of a range a range again. Core re-exports `Range` and the `[]` fns, so no
//! module imports them. `std.range` has the algorithms over ranges.
//!
//! start: `Range`, `Range.rev`, `Range.take`, `Range.step`
//! example: `let r = 2..8 by 3; r.len == 2 and r[5] == 5`
use std.ops.{By}
use std.range.{RealRange}
use std.raw.{check_key, check_range}
use std.seq.{Entry, IndexGet, Keyed, Positional, Indexed, Seq, Sized, Slice}
use std.show.{Fmt}

// A pair's ordinal is row * width + col. Adjacent cells need only a
// column increment and carry. Decode the ordinal at the start or on a jump.
trait RowMajor:
    fn cell(k: Int, adjacent: Bool, mut row: Int, mut col: Int) -> Self

impl<A: Domain, B: Domain> RowMajor for (A, B):
    fn cell(k: Int, adjacent: Bool, mut row: Int, mut col: Int) -> Self:
        let width = B.count
        if adjacent:
            col += 1
            if col == width:
                col = 0
                row += 1
        else:
            row = k / width
            col = k % width
        (A.nth(row), B.nth(col))

/// `lo..hi by step` as a value: `n` values from `lo`, `step` apart. It walks both ways, and its
/// `len`, `first` and `last` are O(1) (R01.8.4). `D` is the kind of its ends; `lo` and `by`
/// count in ordinals of `D`, which for `Int` are the integers themselves.
///
/// example: `let r = 3..10 by 2; r.first == Some(3) and r.last == Some(9)`
pub struct Range<D: Domain>:
    lo: Int
    hi: Int
    by: Int

    /// The number of values visited, accounting for the step.
    ///
    /// cost: \(O(1)\)
    /// example: `(3..10 by 2).len == 4`
    @get pub fn len(self) -> Int:
        Int(count_of(self))

    /// The number of values in the range. Counting with a predicate visits each value.
    ///
    /// cost: \(O(1)\)
    /// empty: `0`
    /// traps: if the count does not fit in `Int`
    /// example: `(2..10 by 3).count() == 3`
    pub fn count(self) -> Int = self.len

    /// The least value, with the value itself as its key, even when walking backwards.
    ///
    /// cost: \(O(1)\)
    /// empty: `None`
    /// traps: never
    /// example: `(2..10 by 3).rev.min()!.val == 2`
    pub fn min(self) -> ?Entry<D, D>:
        if by == 0: return None
        let x = D.nth(if by > 0: lo else: hi)
        Some(Entry(key: x, val: x))

    /// The greatest value, with the value itself as its key.
    ///
    /// cost: \(O(1)\)
    /// empty: `None`
    /// traps: never
    /// example: `(2..10 by 3).max()!.key == 8`
    pub fn max(self) -> ?Entry<D, D>:
        if by == 0: return None
        let x = D.nth(if by > 0: hi else: lo)
        Some(Entry(key: x, val: x))

    /// Whether the walk is a dense, ascending run of keys.
    ///
    /// cost: \(O(1)\)
    /// example: `(2..8).contiguous and not (2..8 by 3).contiguous`
    @get pub fn contiguous(self) -> Bool = by == 1 or by == 0 or lo == hi

    /// The cut before its first value, of a range walked forwards by one (R04.3.1).
    ///
    /// cost: \(O(1)\)
    /// example: `Int((3..7).start) == 3`
    @get pub fn start(self) -> Cut<D> = Cut(lo)

    /// The cut after its last value, of a range walked forwards by one (R04.3.1).
    ///
    /// cost: \(O(1)\)
    /// example: `Int((3..=7).end) == 8`
    @get pub fn end(self) -> Cut<D> = Cut(Int(I128(lo) + count_of(self)))

    /// Whether it holds no position (R04.4.12).
    ///
    /// cost: \(O(1)\)
    /// example: `(3..3).is_empty`
    @get pub fn is_empty(self) -> Bool:
        by == 0

    /// The first value in walk order, or `None` for an empty range.
    ///
    /// cost: \(O(1)\)
    /// example: `(3..7).first == Some(3)`
    @get pub fn first(self) -> ?D:
        if by == 0: None else: Some(D.nth(lo))

    /// The last value reached by the step, or `None` for an empty range.
    ///
    /// cost: \(O(1)\)
    /// example: `(3..10 by 4).last == Some(7)`
    @get pub fn last(self) -> ?D:
        if by == 0: None else: Some(D.nth(hi))

    /// The same values, last first.
    ///
    /// cost: \(O(1)\)
    /// example: `(2..5).rev.collect() == [4, 3, 2]`
    @get pub fn rev(self) -> Range<D>:
        Range(hi, lo, -by)

    /// Yield each position in walk order.
    ///
    /// cost: \(O(n)\) to yield all \(n\) values
    /// example: `(1..6 by 2).each().collect() == [1, 3, 5]`
    pub fn each(self) -> yields lends D:
        if by != 0:
            var k = lo
            var row = 0
            var col = 0
            while true:
                if D: RowMajor:
                    yield D.cell(k, by == 1 and k != lo, mut row, mut col)
                else:
                    yield D.nth(k)
                if k == hi: break
                k += by

    /// Its values ordered by `by` (ties keep walk order) as a new list: a range has no place
    /// to sort in, so `D.sort(by: key)` builds the order of a domain.
    ///
    /// cost: \(O(n \log n)\) comparisons and \(O(n)\) space
    /// example: `domain D = 0..3; let a: [D]Int = [5, 1, 3]; D.sort(by: d => a[d]) == [D(1), D(2), D(0)]`
    pub fn sort<K: Ord>(self; by: D -> lends K) -> List<D>:
        var xs = List(self)
        xs.sort(by: by)
        xs

    /// Without its first `k` values: a range again (R07.4.11).
    ///
    /// cost: \(O(1)\)
    /// example: `(2..7).drop(2).first == Some(4)`
    pub fn drop(self, k: Int = 1) -> Range<D>:
        assert k >= 0, "drop: a negative count"
        if I128(k) < count_of(self): Range(lo + k * by, hi, by)
        else: Range(hi + by, hi + by, 0)

    /// Without its last `k` values: a range again (R07.4.11).
    ///
    /// cost: \(O(1)\)
    /// example: `(2..7).drop_last().last == Some(5)`
    pub fn drop_last(self, k: Int = 1) -> Range<D> = self.rev.drop(k).rev

    /// Its last `k` values: a range again (R07.4.11).
    ///
    /// cost: \(O(1)\)
    /// example: `(2..7).take_last(2).collect() == [5, 6]`
    pub fn take_last(self, k: Int) -> Range<D> = self.rev.take(k).rev

    /// Every `k`-th value, from the first: a range again, so `(3..m).step(2).sum()` is O(1).
    ///
    /// cost: \(O(1)\)
    /// example: `(3..10).step(2).sum() == 24`
    pub fn step(self, k: 1..) -> Range<D>:
        assert k >= 1, "step(k) requires k >= 1"
        if by == 0: Range(lo, hi, by)
        else: Range(
            lo,
            Int(I128(lo) + (count_of(self) - I128(1)) / I128(k) * I128(k) * I128(by)),
            by * k,
        )

    /// Its first `k` values: a range again (R07.4.11).
    ///
    /// cost: \(O(1)\)
    /// example: `(3..7).take(2).collect() == [3, 4]`
    pub fn take(self, k: Int) -> Range<D>:
        assert k >= 0, "take: a negative count"
        if k == 0: Range(lo, lo, 0)
        else:
            if I128(k) < count_of(self): Range(lo, lo + (k - 1) * by, by) else: Range(lo, hi, by)

impl Range<Int>:
    /// The sum of the values, computed by pairing opposite ends.
    ///
    /// cost: \(O(1)\)
    /// empty: `0`
    /// traps: if the sum does not fit in `Int`
    /// example: `(2..10 by 3).sum() == 15`
    pub fn sum(self) -> Int:
        // The doubled sum fits I128 even for every positive Int: Int.max * (Int.max + 1).
        Int(count_of(self) * (I128(self.lo) + I128(self.hi)) / I128(2))

/// `lo..hi by step`; empty when `lo` is past `hi` (R04.4.29).
///
/// cost: \(O(1)\)
/// example: `let r: Range<Int> = range_of(3, 9, 2); r.last == Some(7)`
@role(range_literal)
pub fn range_of<D: Domain>(lo: Int, hi: Int, step: Int, through: Bool = false) -> Range<D>:
    assert step > 0, "a range's step is positive"
    if step == 1:
        if hi < lo or (not through and hi == lo): return Range(lo, lo, 0)
        return Range(lo, if through: hi else: hi - 1, 1)
    let last = if through: I128(hi) else: I128(hi) - I128(1)
    if last < I128(lo): Range(lo, lo, 0)
    else: Range(lo, Int(last - (last - I128(lo)) % I128(step)), step)

/// The bounds a value query reads (decision 812): each end left out is open, so nothing fills
/// it, the low end is always in and the high one in when `hi_in`. A range literal is one where it
/// is wanted, as by `SortedBag.range`: `b.range(..5)` is every key below 5, negatives included,
/// and `b.range(..)` every key. It holds its ends as given, so a `Str` end is lent, not copied.
///
/// example: `let b: Bounds<Int> = ..=5; b.lo == None and b.hi == Some(5) and b.hi_in`
pub struct Bounds<K: Ord>(pub lo: ?K, pub hi: ?K, pub hi_in: Bool):
    /// Whether `k` is inside.
    ///
    /// cost: \(O(1)\) comparisons
    /// empty: `let b: Bounds<Int> = 5..2; not b.holds(3)`
    /// traps: never
    /// example: `fn has(b: Bounds<Str>, k: Str) -> Bool = b.holds(k); has("b".."d", "c") and not has("b".."d", "d")`
    pub fn holds(self, k: K) -> Bool:
        if let a = lo:
            if k < a: return false
        if let b = hi:
            return if hi_in: not (b < k) else: k < b
        true

/// `lo..hi` where a `Bounds<K>` is wanted: the ends as written, `None` for one left out.
///
/// cost: \(O(1)\)
/// example: `let b: Bounds<Int> = bounds_of(Some(2), None, false); b.holds(9) and not b.holds(1)`
@role(bounds_literal)
pub fn bounds_of<K: Ord>(lo: ?K, hi: ?K, through: Bool) -> lends Bounds<K> = Bounds(lo, hi, through)

/// A `Range<D>` of positions where `Bounds<D>` is wanted, as `s.range(c.r..)` over cuts or a
/// `Range<Int>` value passed to `count_in` (decision 812): its first and last positions, both
/// in. An empty one holds nothing.
///
/// traps: a range with a step over 1, whose positions no bounds hold
/// example: `let r = 2..5; let b: Bounds<Int> = r; b.lo == Some(2) and b.hi == Some(4) and b.hi_in`
@coerce
fn bounds_of_range<D: Domain + Ord>(r: Range<D>) -> Bounds<D>:
    assert r.by <= 1, "a range with a step has no bounds"
    if let a = r.first: return Bounds(Some(a), r.last, true)
    let at = D.try_nth(r.lo) ?? D.try_nth(r.lo - 1)
    Bounds(at, at, false)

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

/// An endpoint type determines the range built from a pair of values.
///
/// example: `fn ends<T: Endpoint>(r: T.Range) -> ?(T, T) = T.ends_of(r); ends<Int>(3..6) == Some((3, 5))`
@role(endpoint)
pub trait Endpoint:
    /// The struct `lo..hi` builds from two ends of this type.
    type Range
    /// The first and last values of `r`, `None` when it holds none, so a generic fn reads a
    /// range of its ends whatever struct that is.
    ///
    /// cost: \(O(1)\)
    /// example: `Int.ends_of(3..3) == None`
    fn ends_of(r: Self.Range) -> ?(Self, Self)

impl<D: Domain> Endpoint for D:
    type Range = Range<D>
    fn ends_of(r: Range<D>) -> ?(D, D) = if r.is_empty: None else: Some((r.first!, r.last!))

impl Endpoint for F64:
    type Range = RealRange
    fn ends_of(r: RealRange) -> ?(F64, F64) = Some((r.lo, r.hi))

impl Endpoint for I128:
    type Range = WideRange<I128>
    fn ends_of(r: WideRange<I128>) -> ?(I128, I128) = if r.is_empty: None
        else: Some((r.first!, r.last!))

impl Endpoint for U64:
    type Range = WideRange<U64>
    fn ends_of(r: WideRange<U64>) -> ?(U64, U64) = if r.is_empty: None
        else: Some((r.first!, r.last!))

/// An end type whose values an `I128` holds: a wide range's (R01.8.4).
///
/// example: `let r = U64(1)..U64(4); r.last == Some(U64(3))`
pub trait Wide:
    /// Convert a range endpoint to the integer used for stepping.
    ///
    /// cost: \(O(1)\)
    /// example: `U64(9).wide() == I128(9)`
    fn wide(self) -> I128
    /// Convert a wide integer back to the endpoint type.
    ///
    /// cost: \(O(1)\)
    /// example: `U64.narrow(I128(9)) == U64(9)`
    fn narrow(x: I128) -> Self

impl Wide for I128:
    fn wide(self) -> I128 = self
    fn narrow(x: I128) -> I128 = x

impl Wide for U64:
    fn wide(self) -> I128 = I128(self)
    fn narrow(x: I128) -> U64 = U64(x)

/// `lo..hi`, `lo..=hi` and `lo..hi by k` over `I128` or `U64` ends, as written: its end is held
/// wider than its values, so `U64(0)..=U64(-1)` ends one past `U64`'s greatest value, and its
/// `len` traps only when it passes `Int.MAX` (R01.8.4). A negative `by` walks down.
///
/// example: `let r = U64(3)..=U64(6); r.len == 4 and r.last == Some(U64(6))`
pub struct WideRange<T: Wide>:
    lo: T
    hi: T
    through: Bool
    by: Int

    /// The number of values visited, as an `Int`.
    ///
    /// cost: \(O(1)\)
    /// example: `(U64(3)..U64(6)).len == 3`
    @get pub fn len(self) -> Int:
        let (a, b, k) = walk_of(self)
        if k == 0: 0 else: Int((b - a) / I128(k) + I128(1))

    /// Whether the walk visits zero values.
    ///
    /// cost: \(O(1)\)
    /// example: `(I128(2)..I128(2)).is_empty`
    @get pub fn is_empty(self) -> Bool:
        walk_of(self).2 == 0

    /// The first value in walk order, or `None` for an empty range.
    ///
    /// cost: \(O(1)\)
    /// example: `(U64(3)..U64(6)).first == Some(U64(3))`
    @get pub fn first(self) -> ?T:
        let (a, _, k) = walk_of(self)
        if k == 0: None else: Some(T.narrow(a))

    /// The last value in walk order, or `None` for an empty range.
    ///
    /// cost: \(O(1)\)
    /// example: `(I128(3)..I128(6)).last == Some(I128(5))`
    @get pub fn last(self) -> ?T:
        let (_, b, k) = walk_of(self)
        if k == 0: None else: Some(T.narrow(b))

    /// The same values, last first.
    ///
    /// cost: \(O(1)\)
    /// example: `(U64(3)..U64(6)).rev.first == Some(U64(5))`
    @get pub fn rev(self) -> lends WideRange<T>:
        let (a, b, k) = walk_of(self)
        if k == 0: self else: WideRange(T.narrow(b), T.narrow(a), true, -k)

    /// Yield each wide integer in walk order.
    ///
    /// cost: \(O(n)\) to yield all \(n\) values
    /// example: `(U64(2)..U64(4)).each().collect() == [U64(2), U64(3)]`
    pub fn each(self) -> yields lends T:
        let (a, b, k) = walk_of(self)
        if k != 0:
            var x = a
            while x != b:
                yield T.narrow(x)
                x += I128(k)
            yield T.narrow(b)

    /// The least value where `ok`, false then true along the range, holds; `None` when it never
    /// does.
    ///
    /// cost: \(O(\log n)\) calls of `ok`
    /// example: `(U64(1)..=U64(10)).first_true(x => x >= U64(3)) == Some(U64(3))`
    pub fn first_true(self, ok: T -> Bool) -> ?T:
        var (lo, hi) = (0, self.len)
        while lo < hi:
            let mid = lo + (hi - lo) / 2
            if ok(self.nth(mid)): hi = mid else: lo = mid + 1
        if lo < self.len: Some(self.nth(lo)) else: None

/// The first and last values `r` walks and its step, the step 0 when it walks none.
fn walk_of<T: Wide>(r: WideRange<T>) -> (I128, I128, Int):
    let (a, b, k) = (r.lo.wide(), r.hi.wide(), r.by)
    let up = k > 0
    let none = k == 0 or
        (if up: b < a or not r.through and b == a else: b > a or not r.through and b == a)
    if none: (a, a, 0)
    else:
        let last = if r.through: b elif up: b - I128(1) else: b + I128(1)
        let n = (if up: last - a else: a - last) / I128(if up: k else: -k)
        (a, a + n * I128(k), k)

impl<T: Wide> Seq<T> for WideRange<T>:
    fn iter(self) -> yields lends T:
        for x in self.each(): yield x
impl<T: Wide> Sized for WideRange<T>:
    @get fn len(self) -> Int = self.len
impl<T: Wide> Positional<T> for WideRange<T>:
    fn nth(self, k: Int) -> T uses checks:
        let (a, _, s) = walk_of(self)
        check_key(0 <= k and k < self.len)
        T.narrow(a + I128(k) * I128(s))
impl<T: Wide> Contains<T> for WideRange<T>:
    fn contains(self, x: T) -> Bool:
        let (a, b, k) = walk_of(self)
        let v = x.wide()
        let (lo, hi) = if k > 0: (a, b) else: (b, a)
        k != 0 and lo <= v and v <= hi and (v - a) % I128(k) == I128(0)

/// A wide range prints its values, one gap apart (R10.3).
impl<T: Wide + Show> Show for WideRange<T>:
    fn write_to(self, mut out: Str, sep: ?Str) = self.write_fmt(mut out, sep, Fmt(None, 0, None))
    fn write_fmt(self, mut out: Str, sep: ?Str, fmt: Fmt):
        var first = true
        for x in self.each():
            if not first:
                if let s = sep: out.append(s)
                else: x.gap(mut out)
            x.write_fmt(mut out, None, fmt)
            first = false
    fn gap(self, mut out: Str):
        out.push('\n')

/// `r by k` is `r.step(k)`: every `k`-th value from its first, so `V by 2` and `r.rev by 3` are
/// ranges again (R01.8.4).
impl<D: Domain> By<Int> for Range<D>:
    fn by(self, k: Int) -> Range<D> = self.step(k)

impl<D: Domain> Clone for Range<D>:
    fn clone(a) = Range(a.lo, a.hi, a.by)

/// A range is keyed by its own values, so `(2..5)[3] == 3`, and has no source to lend (R07.2.15).
impl<D: Domain> Keyed<D, D> for Range<D>:
    fn items(self) -> yields lends(self) (D, D):
        for x in self: yield (x, x)
impl<D: Domain> Positional<D> for Range<D>:
    fn nth(self, k: Int) -> D uses checks:
        check_key(0 <= k and I128(k) < count_of(self))
        D.nth(self.lo + k * self.by)
impl<D: Domain> IndexGet<D, D> for Range<D>:
    fn at(self, x: D) -> D uses checks:
        check_key(holds(self, x.ord))
        x
impl<D: Domain> Indexed<D, D> for Range<D>:
    @get fn keys(self) -> Range<D> = self
impl<D: Domain> Contains<D> for Range<D>:
    fn contains(self, x: D) -> Bool:
        holds(self, x.ord)
/// `s[r]`: the view of `s` over the keys in `r`, made in O(1); traps R0101 unless `r` is a run of
/// `s`'s keys (R07.4.6). An empty `r` is the empty view at its start.
///
/// cost: \(O(1)\)
/// example: `let xs = [3, 5, 7]; xs[1..3].collect() == [5, 7]`
@index pub fn slice<S: Indexed<D, T>, D: Domain, T>(
    self: S,
    r: Range<D>,
) -> lends Slice<S> uses checks:
    let (i, ok) = run_in(self.keys, r)
    check_key(ok)
    Slice(self, i, i + r.len)
/// `s[lo..]`, `s[..hi]`, `s[..=hi]` and `s[..]`: an end left out is that end of `s`'s keys; traps
/// R0101 unless the ends are keys of `s` in order, or its end (R07.4.6).
///
/// cost: \(O(1)\)
/// example: `let xs = [3, 5, 7]; xs[..2].collect() == [3, 5]`
@index pub fn slice_ends<S: Indexed<D, T>, D: Domain, T>(
    self: S,
    lo: ?D,
    hi: ?D,
    through: Bool,
) -> lends Slice<S> uses checks:
    let (i, j, ok) = cut_ends(self.keys, lo, hi, through)
    check_key(ok)
    Slice(self, i, j)
/// `r[a..b]` of a range is the sub-range `a..b`, itself a range: a range is keyed by its own
/// values and has no source to view (R07.2.15). Traps R0001 unless `a..b` is a run of `r`'s keys.
///
/// cost: \(O(1)\)
/// example: `let r = 3..9; r[4..7].sum() == 15`
@index pub fn sub_range<D: Domain>(self: Range<D>, r: Range<D>) -> Range<D>:
    let (i, ok) = run_in(self, r)
    check_range(ok)
    part(self, i, r.len)
/// `r[a..]`, `r[..b]`, `r[..=b]` and `r[..]` of a range: the sub-range between the ends, an end
/// left out being `r`'s. Traps R0001 unless the ends are keys of `r` in order, or its end.
///
/// cost: \(O(1)\)
/// example: `let r = 3..9; r[6..].sum() == 21`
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
    fn eq(a, b) = a.len == b.len and
        (a.len == 0 or a.first == b.first and (a.len == 1 or a.by == b.by))
