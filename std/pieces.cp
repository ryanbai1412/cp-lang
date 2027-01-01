//! `D.ranges`: a domain's non-empty ranges as a domain of their own, the keys of an interval DP
//! table (lib/search-dp.md).
//!
//! start: `Piece`, `Piece.len`, `Piece.splits`
//! example: `domain V = 0..3; Piece<V>.count == 6`
use std.domains.{check_value}
use std.math.{isqrt}
use std.ranges.{Range, range_of}
use std.raw.{check_range}

/// A non-empty range of `D`'s positions, from cut `lo` to cut `hi`. `D.ranges` is the domain of
/// all `n(n + 1) / 2` of them, walked by length and then left end, so a piece comes after every
/// piece inside it, and a `[D.ranges]T` holds its cells in that order. A `Range<D>` goes wherever
/// one is wanted, checked non-empty.
///
/// example: `domain V = 0..3; Piece<V>.nth(4).range.len == 2`
@member(ranges)
pub struct Piece<D: Domain>(lo: Int, hi: Int):
    /// The number of positions, at least 1.
    ///
    /// cost: \(O(1)\)
    /// example: `domain V = 0..3; Piece<V>.nth(4).len == 2`
    @get pub fn len(self) -> Int = hi - lo
    /// The first position: a piece is never empty, so this is a `D`, not a `?D`.
    ///
    /// cost: \(O(1)\)
    /// example: `domain V = 0..3; Piece<V>.nth(4).first.ord == 1`
    @get pub fn first(self) -> D = D.nth(lo)
    /// The last position.
    ///
    /// cost: \(O(1)\)
    /// example: `domain V = 0..3; Piece<V>.nth(4).last.ord == 2`
    @get pub fn last(self) -> D = D.nth(hi - 1)
    /// The cut before its first position.
    ///
    /// cost: \(O(1)\)
    /// example: `domain V = 0..3; Piece<V>.nth(4).l.ord == 1`
    @get pub fn l(self) -> Cut<D> = Cut(lo)
    /// The cut after its last position.
    ///
    /// cost: \(O(1)\)
    /// example: `domain V = 0..3; Piece<V>.nth(4).r.ord == 3`
    @get pub fn r(self) -> Cut<D> = Cut(hi)
    /// Its positions as a plain range.
    ///
    /// cost: \(O(1)\)
    /// example: `domain V = 0..3; Piece<V>.nth(4).range.len == 2`
    @get pub fn range(self) -> Range<D> = range_of(lo, hi, 1)
    /// The range without its first `k` positions: `r.drop(1)` is an inner piece.
    ///
    /// cost: \(O(1)\)
    /// example: `domain V = 0..3; Piece<V>.nth(4).drop().first!.ord == 2`
    pub fn drop(self, k: Int = 1) -> Range<D> = self.range.drop(k)
    /// The range without its last `k` positions: `r.drop_last(1)` is an inner piece.
    ///
    /// cost: \(O(1)\)
    /// example: `domain V = 0..3; Piece<V>.nth(4).drop_last().last!.ord == 1`
    pub fn drop_last(self, k: Int = 1) -> Range<D> = self.range.drop_last(k)
    /// Every cut strictly inside it, as the two non-empty pieces on either side: `len - 1` pairs.
    ///
    /// cost: \(O(1)\) per split
    /// example: `domain V = 0..3; Piece<V>.nth(4).splits.count() == 1`
    @get pub fn splits(self) -> yields (Range<D>, Range<D>):
        // Both halves are non-empty. Range stores inclusive endpoints.
        for c in lo + 1..hi: yield (Range(lo, c - 1, 1), Range(c, hi - 1, 1))

/// Walked by length, then left end: the pieces of length `t + 1` come after the
/// `t * (2n + 1 - t) / 2` shorter ones.
impl<D: Domain> Domain for Piece<D>:
    @get fn count() -> Int = D.count * (D.count + 1) / 2
    fn nth(k: Int) -> Piece<D>:
        check_value(0 <= k and k < Piece<D>.count)
        let m = 2 * D.count + 1
        var t = (m - isqrt(m * m - 8 * k)) / 2
        while t > 0 and t * (m - t) / 2 > k: t -= 1
        while (t + 1) * (m - t - 1) / 2 <= k: t += 1
        let lo = k - t * (m - t) / 2
        Piece(lo, lo + t + 1)
    @get fn ord(self) -> Int:
        let t = hi - lo - 1
        t * (2 * D.count + 1 - t) / 2 + lo

/// A range where a piece is wanted: an empty or stepped one traps (lib/search-dp.md).
@coerce
fn piece_of_range<D: Domain>(r: Range<D>) -> Piece<D>:
    check_range(not r.is_empty)
    let (a, b) = (r.first!.ord, r.last!.ord)
    // A singleton is dense at any stride. Longer walks must visit every
    // position between the endpoints, in either direction.
    check_range(r.contiguous or r.rev.contiguous)
    if a <= b: Piece(a, b + 1) else: Piece(b, a + 1)
