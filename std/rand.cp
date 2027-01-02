//! Random numbers from a seed: the same seed gives the same numbers in `cpl run`
//! and in the built C++. `Rng(seed)` is a splitmix64 stream: \(O(1)\) per draw.
//!
//! start: `shuffle`, `Rng`, `Rng.next`
//! example: `var a = [3, 1, 2]; shuffle(mut a); a.sorted() == [1, 2, 3]`

use std.seq.{IndexedMut, Perm, Positional, swap_idx}

/// A type `gen<T>(..)` draws: `gen<T>(args)` is `T.gen(args)`, so a user type with `impl Random`
/// is drawn like a std one, and an impl may take named options (R06.4.3). A `gen()` with no type
/// draws the type its value goes to: `let x: 1..=9 = gen()`. A struct, record or tuple with no
/// impl of its own draws each field in declaration order (decision 709).
///
/// example: `let x: 1..=6 = gen(); 1 <= x <= 6`
@role(random)
@derive
pub trait Random:
    /// A value of `Self` drawn from the program's `rand` stream, within its contract.
    ///
    /// cost: depends on the type, \(O(1)\) for a bounded integer
    /// example: `gen<3..=3>() == 3`
    fn gen() -> Self

/// `gen<Bool>()`: `true` or `false`, each with chance 1/2.
impl Random for Bool:
    fn gen() -> Bool = rand(0, 1) == 1

/// How a domain draws: `gen<V>()` is a position drawn uniformly, `V.nth(rand(0, V.count - 1))`,
/// so a range type `gen<1..=9>()` draws as `rand(1, 9)` does. Each declared domain and each enum
/// without payloads has an impl of this and a `Random` whose `gen` is this one, registered once
/// beside its `Domain` row; its own written `Random` impl replaces that row (decision 702).
///
/// example: `domain D = 0..4; let x = gen<D>(); x.ord < D.count`
@role(uniform)
pub trait Uniform(Domain):
    /// Draw one position uniformly from this nonempty domain.
    ///
    /// cost: one random draw and one call to `Self.nth`
    /// example: `domain D = 0..1; gen<D>() == D(0)`
    fn gen() -> Self = drawn<Self>()

/// `gen<1..=9>()`: a range type draws as a declared domain does.
impl Random for _..=_:
    fn gen() -> Self = drawn<Self>()

fn drawn<D: Domain>() -> D = D.nth(rand(0, D.count - 1))

/// `gen<[V]1..=9>()`: one draw of `E` per key, in `D`'s walk order.
impl<D: Domain, E: Random> Random for [D]E:
    fn gen() -> [D]E = [D] _ => E.gen()

/// `gen<Str>(len: 1..=10, of: "ab")`: a length drawn from `len`, then each character drawn
/// uniformly from `of`. `gen<Str of "ab">(len:)` draws from its alphabet (R06.4.3).
///
/// cost: \(O(n)\) for a drawn length \(n\)
/// example: `let s = gen<Str>(len: 2..=2, of: "x"); s == "xx"`
impl Random for Str:
    fn gen(len: Range<Int> = 1..=10, of: Str = "abcdefghijklmnopqrstuvwxyz") -> Str:
        let n = len.gen()
        var out = ""
        for _ in 0..n: out += of[rand(0, of.len - 1)]
        out

/// A value a draw is made from: `gen(x)` is `x.gen()` (R06.4.3). `Random` draws a type, `gen<T>()`;
/// `Gen` draws from a value, `gen(1..=8)`.
///
/// example: `let x = gen(1..=9 by 2); x % 2 == 1`
pub trait Gen:
    /// What one draw gives.
    type Out
    /// One value drawn from `self` on the program's `rand` stream.
    ///
    /// cost: depends on the source, \(O(1)\) for an integer range
    /// example: `gen(4..5) == 4`
    @free_form
    fn gen(self) -> Self.Out

/// `gen(lo..=hi)`, `gen(lo..hi)`, `gen(lo..=hi by k)`: a position of the range drawn uniformly,
/// `r.nth(rand(0, r.len - 1))`, so `gen(lo..=hi)` draws as `rand(lo, hi)` does. An empty range
/// traps as `rand` does.
impl<D: Domain> Gen for Range<D>:
    type Out = D
    fn gen(self) -> D = self.nth(rand(0, self.len - 1))

/// Shuffle `a` in place, uniformly (Fisher-Yates), drawing from the program's `rand` stream.
///
/// For `i` from `a.len - 1` down to `1`, swap positions `i` and `rand(0, i)`, so a run's seed
/// fixes the order in `cpl run` and the built C++ alike. For a stream of your own, use
/// `Rng.shuffle`.
///
/// cost: \(O(n)\)
/// empty: `var a = List<Int>(); shuffle(mut a); a.len == 0`
/// traps: never
/// example: `var a = [3, 1, 2]; shuffle(mut a); a.sorted() == [1, 2, 3]`
/// example: `var a = [9]; shuffle(mut a); a == [9]`
pub fn shuffle<S: IndexedMut<D, T>, D: Domain, T>(mut a: S):
    for i in (1..a.len).rev: a.swap_idx(i, rand(0, i))

/// `gen<Perm<V>>()`: every permutation of `V` equally likely.
impl<V> Random for Perm<V>:
    fn gen() -> Perm<V>:
        var p: [V]V = [V] v => v
        shuffle(mut p)
        Perm(p)

/// A seeded random source, for a run you can replay: `Rng.new(seed)` gives the same stream each
/// time, and `int`, `float`, `chance`, `pick`, `shuffle`, `perm` and `sample` draw from it.
///
/// example: `var a = Rng(42); var b = Rng(42); a.next() == b.next()`
pub struct Rng(var s: U64):
    /// A deterministic stream of random bits seeded by `seed`.
    ///
    /// The state is `U64(seed)` (two's complement for negative seeds) and each `next()` is one
    /// splitmix64 step, so equal seeds give equal streams on every build and target. There is no
    /// time-seeded constructor: tests and stress runs replay exactly.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var r = Rng(0); r.next() == 0xE220A8397B1DCDAF`
    /// example: `var a = Rng(7); var b = Rng(7); a.next() == b.next()`
    pub fn new(seed: Int) -> Rng = Rng(U64(seed))
    /// The next 64 random bits: one splitmix64 step.
    ///
    /// The state advances by `0x9E3779B97F4A7C15` (wrapping) and the result is the splitmix64 mix of
    /// the new state: `z ^= z >> 30; z *= 0xBF58476D1CE4E5B9; z ^= z >> 27; z *= 0x94D049BB133111EB;
    /// z ^= z >> 31`, all wrapping. Every other `Rng` method draws its bits from `next`.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var r = Rng(0); r.next(); r.next() == 0x6E789E6AA1B965F4`
    /// example: `var r = Rng(1); r.next() == 10451216379200822465`
    pub fn next(mut self) -> U64:
        s = s + U64(-7046029254386353131)
        var z = s
        z = (z ^ (z >> 30)) * U64(-4658895280553007687)
        z = (z ^ (z >> 27)) * U64(-7723592293110705685)
        z ^ (z >> 31)
    /// A random integer in `lo..=hi`, both ends inclusive, from one `next()`.
    ///
    /// For a width of `n = hi - lo + 1`, the result is `lo + next() % n`. When the width
    /// does not divide 2⁶⁴, the first `2⁶⁴ % n` values each have one extra preimage.
    ///
    /// cost: \(O(1)\)
    /// empty: `var r = Rng(1); r.int(3, 2) == 3` (traps R0401)
    /// traps: when `lo > hi`
    /// example: `var r = Rng(1); let x = r.int(1, 6); 1 <= x and x <= 6`
    /// example: `var r = Rng(1); r.int(1, 30) == 6`
    /// example: `var r = Rng(5); r.int(4, 4) == 4`
    pub fn int(mut self, lo: Int, hi: Int) -> Int:
        assert lo <= hi, "`int` needs `lo <= hi`"
        // `hi - lo + 1` is up to 2 ** 64, past an `Int`, when `lo` is negative.
        if lo >= 0: return lo + Int(self.next() % (U64(hi - lo) + U64(1)))
        let width = I128(hi) - I128(lo) + I128(1)
        Int(I128(lo) + I128(self.next()) % width)
    /// A uniformly random `F64` in `[0, 1)`: the top 53 bits of `next()` times `2^-53`.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var r = Rng(5); let x = r.float(); 0.0 <= x and x < 1.0`
    pub fn float(mut self) -> F64 = F64(Int(self.next() >> 11)) / 9007199254740992.0
    /// True with probability `p`: `float() < p`.
    ///
    /// `p <= 0` is always false and `p >= 1` always true; both still consume one draw so the
    /// stream stays aligned whatever `p` is.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var r = Rng(3); r.chance(1.0) == true`
    /// example: `var r = Rng(3); r.chance(0.0) == false`
    pub fn chance(mut self, p: F64) -> Bool = self.float() < p
    /// A random element of `xs` at position `int(0, xs.len - 1)`.
    ///
    /// The position is zero-based, so any key type works. An empty `xs` returns `None` without
    /// drawing.
    ///
    /// cost: \(O(1)\)
    /// empty: `var r = Rng(1); var q = Rng(1); let p = r.pick(List<Int>()); p == None and r.next() == q.next()`
    /// traps: never
    /// example: `var r = Rng(1); r.pick([7]) == Some(7)`
    /// example: `var r = Rng(1); let x = r.pick([4, 5, 6])!; 4 <= x and x <= 6`
    /// example: `let e: List<Int> = []; var r = Rng(1); r.pick(e) == None`
    pub fn pick<S: Positional<T>, T: Clone>(mut self, xs: S) -> ?T:
        if xs.len == 0: return None
        Some(xs.nth(self.int(0, xs.len - 1)).clone())
    /// Shuffle `a` in place using Fisher-Yates.
    ///
    /// For `i` from `a.len - 1` down to `1`, swap positions `i` and `int(0, i)`. Positions are
    /// zero-based, so this works on any `IndexedMut`: a `List`, a `[D]T` over any domain, a `Str`.
    /// Keys stay where they are; only the values move.
    ///
    /// cost: \(O(n)\)
    /// empty: `var r = Rng(2); var q = Rng(2); var a = List<Int>(); r.shuffle(mut a); a.len == 0 and r.next() == q.next()`
    /// traps: never
    /// example: `var r = Rng(2); var a = [3, 1, 2]; r.shuffle(mut a); a.sorted() == [1, 2, 3]`
    /// example: `var r = Rng(2); var a = [9]; r.shuffle(mut a); a == [9]`
    pub fn shuffle<S: IndexedMut<D, T>, D: Domain, T>(mut self, mut a: S):
        for i in (1..a.len).rev: a.swap_idx(i, self.int(0, i))
    /// A random permutation of the domain `D`, as a `[D]D`.
    ///
    /// It is the identity `[D]D` shuffled with `shuffle`, so a seed fixes the result. Every element
    /// of `D` appears exactly once among the values.
    ///
    /// cost: \(O(n)\)
    /// order: keyed by `D`; each element of `D` appears once
    /// traps: never
    /// example: `domain V = 0..4; var r = Rng(4); let p = r.perm<V>(); p.distinct().len == 4`
    pub fn perm<D>(mut self) -> [D]D:
        var p: [D]D = [D] d => d
        self.shuffle(mut p)
        p
    /// `k` elements of `from` at distinct positions in random order.
    ///
    /// It runs a partial Fisher-Yates over a copy of the positions: for `i` in `0..k`, swap
    /// positions `i` and `int(i, n - 1)`, then return the values at the first `k` positions. Equal
    /// values at different positions can both be chosen.
    ///
    /// cost: \(O(\lvert \mathit{from} \rvert)\)
    /// empty: `var r = Rng(9); r.sample(0, from: List<Int>()) == []`
    /// order: the order drawn (random); a new `List`, keyed from 0
    /// traps: when `k` is not in `0..=from.len`
    /// example: `var r = Rng(9); r.sample(3, from: [5, 6, 7]).sorted() == [5, 6, 7]`
    /// example: `var r = Rng(9); r.sample(0, from: [5, 6, 7]) == []`
    /// example: `var r = Rng(9); r.sample(2, from: [1, 1, 1]) == [1, 1]`
    pub fn sample<S: Positional<T>, T: Clone>(mut self, k: Int, from: S) -> List<T>:
        let n = from.len
        assert 0 <= k <= n
        var pos = List(0..n)
        for i in 0..k: pos.swap_idx(i, self.int(i, n - 1))
        [from.nth(pos[i]).clone() for i in 0..k]

impl Show for Rng:
    /// Its state, as `rng state s`; generators with equal states give equal streams.
    ///
    /// example: `"{Rng(7)}" == "rng state 7"`
    fn show(r) = "rng state {r.s}"
