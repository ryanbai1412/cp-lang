//! `Domain`: the positions of a domain (R04.2), `Int` as one, and `Cut<D>`, the places between
//! them. Core re-exports both, so no module imports them.
//!
//! start: `Domain`, `Ordered`, `Domain.count`, `Cut`
//! example: `Int.nth(3) == 3 and 5.next! == 6`
use std.memo.{MemoTable}
use std.ranges.{Range, range_of}
use std.raw.{check_range}
use std.seq.{Seq}

/// Check a value invariant, trapping if `ok` is false.
///
/// cost: \(O(1)\)
/// example: `let k = 2; check_value(k < 3); k == 2`
@role(variant_check)
pub fn check_value(ok: Bool) = @intrinsic("value_check")

/// The positions of a domain (R04.2): `D: Domain` takes any domain, and every domain has it.
///
/// example: `domain D = 5..8; D.nth(1).ord == 1`
@role(positions)
pub trait Domain:
    /// `D.count`: how many positions it has.
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D.count == 3`
    @get fn count() -> Int = @intrinsic("dom_count")
    /// `D.counted`: whether it is declared by a count alone (`domain E = [m]`), so `io.base`
    /// shifts it on input and output (R10.2.2).
    ///
    /// cost: \(O(1)\)
    /// example: `domain E = [4]; E.counted`
    @get fn counted() -> Bool = @intrinsic("dom_counted")
    /// `D.all`: every position, in walk order (R04.2.30). A value's `s.all(p)` is another member.
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D.all.collect() == [D(5), D(6), D(7)]`
    @get fn all() -> Range<Self> = range_of(0, Self.count, 1)
    /// `D.range`: the whole range, the same as `..` (R04.2.4).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D.range.len == D.count`
    @get fn range() -> Range<Self> = Self.all
    /// `D.nth(k)`: the position `k` steps into its walk; traps past its end (R04.2.9).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D.nth(0) == D(5)`
    fn nth(k: Int) -> Self = @intrinsic("dom_nth")
    /// `D.try_nth(k)`: the position `k` steps into its walk, or `None` past either end (R04.2.32).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D.try_nth(3) == None`
    fn try_nth(k: Int) -> ?Self = if 0 <= k and k < Self.count: Some(Self.nth(k)) else: None
    /// `D.mask(xs)`: a `[D]Bool` marking the positions `xs` yields (R04.2.1).
    ///
    /// cost: \(O(D.count + n)\) for \(n\) positions yielded, plus the cost of the walk
    /// example: `domain D = 5..8; let seen = D.mask([D(5), D(7)]); seen[D(5)] and not seen[D(6)]`
    fn mask<S: Seq<Self>>(xs: S) -> [Self]Bool:
        var m: [Self]Bool = false
        for v in xs: m[v] = true
        m
    /// `D.fills(n)`: whether `n` values, one per position, fill it, as a list read as `[D]T`
    /// must (R02.8.2).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D.fills(3) and not D.fills(2)`
    fn fills(n: Int) -> Bool = n == Self.count
    /// Whether ordinal `k` names a cut, including the end cut.
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 0..3; D.has_cut(3) and not D.has_cut(4)`
    fn has_cut(k: Int) -> Bool = 0 <= k and k <= Self.count
    /// Whether the dense run starting at ordinal `lo` is a legal stored table.
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 0..3; D.covers(0, 3) and not D.covers(1, 2)`
    fn covers(lo: Int, n: Int) -> Bool = lo == 0 and n == Self.count
    /// `D.row_starts(k)`: whether the position `k` steps into the walk starts a printed row, as
    /// each row of `[R, C]T` does: such an array prints one row per line (R10.3.6).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; not D.row_starts(1)`
    fn row_starts(k: Int) -> Bool = false
    /// `v.ord`: how many positions come before `v` in the walk (R04.2.15).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D(7).ord == 2`
    @get fn ord(self) -> Int = @intrinsic("dom_ord")

/// The order of a domain's positions (R04.2.31): stepping to a neighbour, the cuts around a
/// position and its integer. Every core domain has it; a library domain, which only counts its
/// values, does not, so a generic body that steps bounds `D: Ordered`.
///
/// example: `domain D = 5..8; D(6).next == Some(D(7))`
@role(order)
pub trait Ordered(Domain):
    /// `D.at(x)`: the position with integer `x`, or `None` outside it (R04.2.8).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D.at(5) == Some(D(5)) and D.at(8) == None`
    fn at(x: Int) -> ?Self = @intrinsic("dom_at")
    /// `D.wrap(k)`: the position `k` steps into its walk, Euclidean mod `D.count` (R04.2.13).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D.wrap(-1) == D(7)`
    fn wrap(k: Int) -> Self = Self.nth((k % Self.count + Self.count) % Self.count)
    /// `v.next(k)`: the position `k` after `v` in the walk, or `None` past its end (R04.3.1).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D(7).next == None`
    @get fn next(self, k: Int = 1) -> ?Self = Self.try_nth(self.ord + k)
    /// `v.prev(k)`: the position `k` before `v` in the walk, or `None` past its start (R04.3.1).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D(7).prev(2) == Some(D(5))`
    @get fn prev(self, k: Int = 1) -> ?Self = self.next(-k)
    /// `v.l`: the cut just before `v`; `v.l(k)`, the left cut of the `k` positions ending at `v`
    /// (R04.3.1).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; Int(D(6).l) == 1`
    @get fn l(self, k: Int = 1) -> Cut<Self> = Cut(self.ord + 1 - k)
    /// `v.r`: the cut just after `v`; `v.r(k)`, the right cut of the `k` positions from `v`
    /// (R04.3.1).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; Int(D(6).r) == 2`
    @get fn r(self, k: Int = 1) -> Cut<Self> = Cut(self.ord + k)
    /// `v.after`, `v.before`: the pieces `v.r..` and `..v.l` of its domain (R04.2.19).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D(5).after.len == 2`
    @get fn after(self) -> Range<Self> = range_of(self.ord + 1, Self.count, 1)
    /// The positions strictly before this one, in walk order.
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D(6).before.len == 1`
    @get fn before(self) -> Range<Self> = range_of(0, self.ord, 1)

/// A library type is a domain by implementing `Index`: `count` positions, `ord` a value's place in
/// the walk and `nth` the value at a place (R04.2.26). The impl's own code is checked: `nth` sees
/// only `0..count` and every `ord` it gives lands there (R04.2.27).
///
/// example: `Char.nth(65) == 'A'`
pub trait Index:
    /// The number of positions in the walk.
    ///
    /// cost: \(O(1)\) for `Char`, otherwise determined by the implementation
    /// example: `Char.count == 128`
    @was(K)
    @get fn count() -> Int
    /// The zero-based position of this value in the walk.
    ///
    /// cost: \(O(1)\) for `Char`, otherwise determined by the implementation
    /// example: `'A'.ord == 65`
    @was(to_idx)
    @get fn ord(self) -> Int
    /// The value at zero-based position `k`.
    ///
    /// cost: \(O(1)\) for `Char`, otherwise determined by the implementation
    /// example: `Char.nth(97) == 'a'`
    @was(from_idx)
    fn nth(k: Int) -> Self

impl<T: Index> Domain for T:
    @get fn count() -> Int = T.count
    fn nth(k: Int) -> T:
        check_range(0 <= k and k < T.count)
        T.nth(k)
    @get fn ord(self) -> Int:
        let k = self.ord
        check_range(0 <= k and k < T.count)
        k

/// `Int` is a domain: its integers are its positions (R04.2.18), every one of them.
impl Domain for Int:
    fn try_nth(k: Int) -> ?Int = Some(k)
    /// A list's keys are `0..n` for any `n`, so a list reads as `[Int]T` whatever its length.
    fn fills(n: Int) -> Bool = true
    fn covers(lo: Int, n: Int) -> Bool = true
    fn has_cut(k: Int) -> Bool = true

impl Ordered for Int:
    fn at(x: Int) -> ?Int = x
    @get fn next(self, k: Int = 1) -> ?Int = Some(self + k)
    @get fn prev(self, k: Int = 1) -> ?Int = Some(self - k)

/// `Char` is a domain of its 128 codes, so an alphabet needs no declared range: `Trie<Char>`,
/// `[Char]Int`. Like any `Index` type it has no order of its own; `'a'..='z'` has one.
impl Index for Char:
    @get fn count() -> Int = 128
    @get fn ord(self) -> Int = Int(self)
    fn nth(k: Int) -> Char = Char(k)

impl Finite for Char

/// A Boolean axis walks false, then true. Its positions have no stepping operations.
impl Index for Bool:
    @get fn count() -> Int = 2
    @get fn ord(self) -> Int = Int(self)
    fn nth(k: Int) -> Bool = k == 1

impl Finite for Bool

/// A range type is a domain of its own positions, not `Int`'s: `(1..=3).at(9)` is `None`.
impl Domain for _..=_

impl Ordered for _..=_

/// A type with finitely many values, so a dense table over it has an end (R06.4.1): a declared
/// domain, a fieldless enum, `Bool`, `Char`, a range, cuts or subsets of a finite domain, or a tuple
/// of finite keys. `Int` is unbounded.
///
/// example: `domain D = 5..8; var seen: [D]Bool = false; seen[D(6)] = true; seen[D(6)]`
@on_unimplemented(code: E0311, "a dense table needs finitely many keys, and `{T}` has no end")
@role(finite)
pub trait Finite

impl Finite for _..=_

impl<D: Domain + Finite> Finite for Cut<D>

impl<A: Finite, B: Finite> Finite for (A, B)
impl<A: Finite, B: Finite, C: Finite> Finite for (A, B, C)
impl<A: Finite, B: Finite, C: Finite, E: Finite> Finite for (A, B, C, E)

/// The table `@memo(array)` keeps: a slot for each position of `K`, made on the first `set`
/// (R06.4.1).
///
/// example: `domain D = 5..8; let cache = MemoArray<D, Int>(); cache.slots.len == 0`
@memo_table(array)
pub struct MemoArray<K: Domain + Finite, V>:
    /// Each position's result by its ordinal, once one is kept; empty until the first `set`.
    pub var slots: List<?V> = []

impl<K: Domain + Finite, V: Clone> MemoTable<K, V> for MemoArray<K, V>:
    fn get(self, k: K) -> ?V = if slots.len == 0: None else: slots[k.ord].clone()
    fn set(mut self, k: K, var v: V):
        if slots.len == 0: slots = List.filled(K.count, None)
        slots[k.ord] = Some(v)

/// A cut of `D`: the place between two neighbouring positions, or at either end, with `k`
/// positions before it. `D.cuts` names its type and, as a value, the domain of them (R04.2.5).
/// Its one field is `k`, so it prints as that integer (R04.2.16, R10.3.5).
///
/// example: `domain D = 5..8; let c = D.cuts(1); c.l == Some(D(5)) and c.r == Some(D(6))`
@member(cuts)
@role(cuts)
pub struct Cut<D: Domain>:
    k: Int

    /// `c.l`: the position just before `c`, or `None` at the start (R04.3.2).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D.cuts(0).l == None`
    @get pub fn l(self) -> ?D:
        D.try_nth(k - 1)

    /// `c.r`: the position just after `c`, or `None` at the end (R04.3.2).
    ///
    /// cost: \(O(1)\)
    /// example: `domain D = 5..8; D.cuts(3).r == None`
    @get pub fn r(self) -> ?D:
        D.try_nth(k)

/// A domain's cuts are a domain, one more than its positions, walked in order; a cut's integer
/// is how many positions come before it, whatever the base (R04.2.5, R04.2.16, R04.2.17).
impl<D: Domain> Domain for Cut<D>:
    @get fn count() -> Int = D.count + 1
    fn nth(k: Int) -> Cut<D>:
        check_value(D.has_cut(k))
        Cut(k)
    @get fn ord(self) -> Int = k

/// A domain's cuts are in order, whatever its positions are (R04.2.31).
impl<D: Domain> Ordered for Cut<D>:
    fn at(x: Int) -> ?Cut<D> = if D.has_cut(x): Some(Cut(x)) else: None

/// `D.cuts(k)`: the cut with `k` positions before it; traps R0102 past the ends (R04.2.17).
impl<D: Domain> Into<Cut<D>> for Int:
    fn into(self) -> Cut<D>:
        check_value(D.has_cut(self))
        Cut(self)

/// `Int(c)`: how many positions come before `c` (R04.2.16).
impl<D: Domain> Into<Int> for Cut<D>:
    fn into(self) -> Int = k

/// A run's ends as cuts: `[r]T` covers the keys from `r.start` to `r.end` (R04b.1.5).
///
/// example: `let r = 2..5; Int(r.end) - Int(r.start) == 3`
@role(range_bounds)
pub trait RangeEnds<D: Domain>:
    /// The cut immediately before the run.
    ///
    /// cost: \(O(1)\)
    /// example: `Int((2..5).start) == 2`
    fn start(self) -> Cut<D>
    /// The cut immediately after the run.
    ///
    /// cost: \(O(1)\)
    /// example: `Int((2..5).end) == 5`
    fn end(self) -> Cut<D>

impl<D: Domain> RangeEnds<D> for Range<D>:
    fn start(self) -> Cut<D>:
        check_range(self.contiguous)
        self.start
    fn end(self) -> Cut<D> = self.end
