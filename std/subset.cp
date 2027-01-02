//! Subsets of a small domain as one machine word: the mask of mask DP with its domain kept.
//! Use `a & b` for subset intersection, `a | b` for union, `a - b` for difference and
//! `a ^ b` for symmetric difference.
//!
//! start: `Subset`, `Subset.contains`, `Subset.with`, `Subset.len`, `Subset.full`
//! example: `domain B = 0..4; let a = Subset<B>.single(B(1)); let b = a.with(B(3)); B(3) in b and (a & b) == a`

use std.math.{popcount, ctz}
use std.rand.Random
use std.seq.{Seq}

impl<B: Domain> Seq<B> for Subset<B>:
    /// What `for b in s` walks: the members, as `s.items`.
    ///
    /// cost: \(O(1)\) per member
    /// empty: `domain B = 0..4; Subset<B>.empty.each().collect() == []`
    /// order: increasing in `B`'s order (increasing bit index)
    /// traps: never
    /// example: `domain B = 0..4; [b for b in Subset<B>.single(B(3)).with(B(1))] == [B(1), B(3)]`
    fn iter(self) -> yields lends B:
        var m = bits
        while m != U64(0):
            yield B.nth(ctz(m))
            m &= m - U64(1)

/// A subset of a domain `B` of at most 64 members, stored as one word.
/// Test a member with `i in a` or `i not in a`. Test whether all of `a` is in `b`
/// with `(a & b) == a`. Both tests take \(O(1)\).
///
/// For two subsets of the same domain, use `a & b` for intersection, `a | b` for union,
/// `a - b` for difference and `a ^ b` for symmetric difference (members of exactly one).
/// Each returns a new subset in \(O(1)\).
///
/// Bit `k` represents `B`'s `k`-th position. `B.subsets` is the domain of all `2^|B|`
/// subsets, so `[B.subsets]T` is a mask-DP table. Start with `Subset<B>.empty`, not `{}`.
///
/// To read integer masks, use `type A = B.subsets` and `let masks: [n]A = read()`.
/// The alias keeps the subset operations. `domain A = B.subsets` creates a new
/// position type instead, so `masks[0] & masks[1]` would fail.
/// For one random mask use `gen<A>()`. For a fresh draw per cell use `gen<[n]A>()`.
///
/// example: `domain B = 0..4; let a = Subset<B>.empty.with(1).with(3); let b = Subset<B>.empty.with(2).with(3); (a & b) == Subset<B>.single(B(3))`
/// example: `domain B = 0..3; type A = B.subsets; let masks: [2]A = read(); Int(masks[0] & masks[1]) == 4` (stdin `5 6`)
@member(subsets)
pub struct Subset<B: Domain>(var bits: U64):
    /// The empty subset. There is no `{}` literal: `{}` is an empty block.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain B = 0..4; Subset<B>.empty.len == 0`
    @get pub fn empty() -> Subset<B> = Subset(U64(0))

    /// Every member of `B`: the word with its low `|B|` bits set.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain B = 0..4; Subset<B>.full.len == 4`
    @get pub fn full() -> Subset<B>:
        if B.count >= 64: return Subset(U64(0) - U64(1))
        Subset((U64(1) << B.count) - U64(1))

    /// `{b}`: the subset whose only member is `b`.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain B = 0..4; Subset<B>.single(B(2)).items.collect() == [B(2)]`
    pub fn single(b: B) -> Subset<B> = Subset(U64(1) << b.ord)

    /// The subset of the members `xs` yields; one yielded twice is in it once. This is how a set
    /// read from input becomes a `Subset`: `Subset<B>.of(read<[k]B>())`.
    ///
    /// cost: \(O(n)\) for the `n` members `xs` yields
    /// empty: `domain B = 0..4; let xs: List<B> = []; Subset<B>.of(xs).len == 0`
    /// traps: never
    /// example: `domain B = 0..4; Subset<B>.of([B(1), B(3), B(1)]).len == 2`
    pub fn of<S: Seq<B>>(xs: S) -> Subset<B>:
        var s = Subset<B>.empty
        for b in xs: s = s.with(b)
        s

    /// The number of members (a popcount).
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain B = 0..4; Subset<B>.single(B(0)).with(B(3)).len == 2`
    @get pub fn len(self) -> Int = popcount(bits)

    /// Whether the subset has no members.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain D = 0..4; Subset<D>.empty.is_empty and not Subset<D>.single(D(1)).is_empty`
    @get pub fn is_empty(self) -> Bool = bits == U64(0)

    /// `self` with `b` added. Adding a member already present returns `self` unchanged.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain B = 0..4; Subset<B>.empty.with(B(1)).with(B(1)) == Subset<B>.single(B(1))`
    pub fn with(self, b: B) -> Subset<B> = Subset(bits | (U64(1) << b.ord))

    /// `self` with `b` removed. Removing a non-member returns `self` unchanged.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain B = 0..4; Subset<B>.full.without(B(0)).len == 3`
    /// example: `domain B = 0..4; Subset<B>.empty.without(B(2)) == Subset<B>.empty`
    pub fn without(self, b: B) -> Subset<B> = Subset(bits & ((U64(1) << b.ord) ^ (U64(0) - U64(1))))

    /// Add `b` when `on`, remove it otherwise, in place (as `Bitset.set`).
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain B = 0..4; var s = Subset<B>.empty; s.set(B(2), true); s.set(B(0), false); s == Subset<B>.single(B(2))`
    pub fn set(mut self, b: B, on: Bool):
        bits = if on: self.with(b).bits else: self.without(b).bits

    /// A new set with every member `k` places up (down for a negative `k`); members that leave `B`
    /// are dropped (as `Bitset.shifted`).
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain B = 0..4; Subset<B>.single(B(1)).with(B(3)).shifted(1) == Subset<B>.single(B(2))`
    /// example: `domain B = 0..4; Subset<B>.single(B(1)).shifted(-2) == Subset<B>.empty`
    pub fn shifted(self, k: Int) -> Subset<B>:
        if k >= 64 or k <= -64: return Subset(U64(0))
        if k >= 0: return Subset((bits << k) & Subset<B>.full.bits)
        Subset(bits >> -k)

    /// The members of `B` not in `self`; no bit at or above `|B|` is ever set.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain B = 0..4; Subset<B>.single(B(0)).complement().len == 3`
    /// example: `domain B = 0..4; Subset<B>.empty.complement() == Subset<B>.full`
    pub fn complement(self) -> Subset<B> = Subset(bits ^ Subset<B>.full.bits)

    /// The least member in `B`'s order (the lowest set bit, by count-trailing-zeros), `None`
    /// for the empty subset. Peels one member per step in a mask DP: `s.first()` then `s.without(b)`.
    ///
    /// cost: \(O(1)\)
    /// empty: `domain B = 0..4; Subset<B>.empty.first() == None`
    /// ties: `domain B = 0..4; Subset<B>.single(B(3)).with(B(1)).with(B(1)).first() == Some(B(1))`
    /// traps: never
    /// example: `domain B = 0..4; Subset<B>.single(B(3)).with(B(1)).first() == Some(B(1))`
    /// example: `domain B = 0..4; Subset<B>.empty.first() == None`
    pub fn first(self) -> ?B:
        if bits == U64(0): return None
        Some(B.nth(ctz(bits)))

    /// The members in `B`'s order; `for b in s` walks the same sequence.
    ///
    /// cost: \(O(1)\) per member
    /// empty: `domain B = 0..4; Subset<B>.empty.items.collect() == []`
    /// order: increasing in `B`'s order (increasing bit index)
    /// traps: never
    /// example: `domain B = 0..4; Subset<B>.single(B(3)).with(B(1)).items.collect() == [B(1), B(3)]`
    @get pub fn items(self) -> yields lends B:
        var m = bits
        while m != U64(0):
            yield B.nth(ctz(m))
            m &= m - U64(1)

    /// Every subset of `self`, `self` first and the empty subset last: the submask walk
    /// `g = (g - 1) & self`, so the masks come in decreasing order as words. `2^s.len` subsets.
    ///
    /// cost: \(O(1)\) per subset, `2^s.len` subsets
    /// empty: `domain B = 0..3; Subset<B>.empty.subsets.collect() == [Subset<B>.empty]`
    /// order: decreasing as words: `self` first, the empty subset last
    /// traps: never
    /// example: `domain B = 0..3; let s = Subset<B>.single(B(0)).with(B(1)); s.subsets.map(g => g.first()).collect() == [Some(B(0)), Some(B(1)), Some(B(0)), None]`
    @get pub fn subsets(self) -> yields Subset<B>:
        var g = bits
        while true:
            yield Subset(g)
            if g == U64(0): break
            g = (g - U64(1)) & bits

    /// Every superset of `self` within `B`, `self` first and `B` last: the walk
    /// `g = (g + 1) | self`, so the masks come in increasing order as words. `2^(|B| - s.len)`
    /// supersets.
    ///
    /// cost: \(O(1)\) per superset, `2^(|B| - s.len)` supersets
    /// empty: `domain B = 0..2; Subset<B>.empty.supersets.collect() == [Subset<B>.empty, Subset<B>.single(B(0)), Subset<B>.single(B(1)), Subset<B>.full]`
    /// order: increasing as words: `self` first, `Subset<B>.full` last
    /// traps: never
    /// example: `domain B = 0..3; Subset<B>.single(B(1)).supersets.map(g => g.len).collect() == [1, 2, 2, 3]`
    @get pub fn supersets(self) -> yields Subset<B>:
        let all = Subset<B>.full.bits
        var g = bits
        while true:
            yield Subset(g)
            if g == all: break
            g = (g + U64(1)) | bits

/// Draw a uniform subset in one word, even when the subsets are too many to enumerate.
impl<B: Domain> Random for Subset<B>:
    fn gen() -> Subset<B> = Subset(U64(rand(Int.MIN, Int.MAX)) & Subset<B>.full.bits)

impl<B: Domain> Contains<B> for Subset<B>:
    /// `b in s` tests membership. `b not in s` negates it.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain B = 0..4; let s = Subset<B>.single(B(1)); B(1) in s and B(2) not in s`
    fn contains(self, b: B) -> Bool = (bits >> b.ord) & U64(1) == U64(1)

impl BitOr for Subset<B>:
    fn bitor(a, b) = Subset(a.bits | b.bits)

impl BitAnd for Subset<B>:
    fn bitand(a, b) = Subset(a.bits & b.bits)

impl BitXor for Subset<B>:
    fn bitxor(a, b) = Subset(a.bits ^ b.bits)

impl Sub for Subset<B>:
    fn sub(a, b) = Subset(a.bits & (b.bits ^ (U64(0) - U64(1))))

/// A dense memo table has one slot per subset, subject to the same limit as `count`.
impl<B: Domain + Finite> Finite for Subset<B>

/// A subset's position among the `2^n` subsets of `B`, for at most 25 values.
///
/// trap: `domain B = 0..26; Subset<B>.count`
impl Index for Subset<B: Domain>:
    let count = subset_count(B.count)
    @get fn ord(self) -> Int = Int(bits)
    fn nth(k: Int) -> Subset<B> = Subset(U64(k))

impl Into<Int> for Subset<B>:
    fn into(self) -> Int = Int(bits)

/// `2^n`, the number of subsets of `n` values, trapping in every build above 25 values.
fn subset_count(n: Int) -> Int:
    if n > 25: too_many(n)
    1 << n

// Keep the formatting buffers off the hot path through ord and nth.
fn too_many(n: Int):
    with checks(asserts: on):
        assert false, "Subset over {n} values: at most 25"

impl Show for Subset<B>:
    fn show(s) = "{Int(s.bits)}"
