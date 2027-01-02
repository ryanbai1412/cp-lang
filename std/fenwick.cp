//! Fenwick tree (binary indexed tree) over a domain: point add, range sum.
//!
//! start: `Fenwick`, `RangeFenwick`, `DualFenwick`, `Fenwick2D`
//! example: `Fenwick([1, 2, 3]).all == 6`
use std.algebra.{Group, Monoid, RangeFold, Summand}
use std.math.{bit_ceil}
use std.range.{Len, ends}
use std.seq.{deduped, sum}
use std.show.{Fmt, Inspect}

/// Point add and range sum over anything with `+` and `-` (`Int`, `Mod<P>`).
/// `Fenwick<D, Int>()` starts at zero and `Fenwick<D, Int>(a)` from an array, in \(O(n)\).
/// `add`, `prefix` and `sum` are \(O(\log n)\); memory is n + 1 values.
/// A range is one prefix minus another, so there is no "Fenwick on max": that is a `SegTree`.
///
/// example: `var f = Fenwick([1, 2, 3]); f.add(0, 10); f.all == 16`
pub struct Fenwick<D: Ordered, T: Add + Sub>:
    t: List<T>

    /// An all-zero Fenwick tree over `D`. The values must form a group under `+` and `-`
    /// (`Int`, `Mod<P>`, `F64`), since a range sum is one prefix minus another.
    ///
    /// cost: \(O(\lvert D \rvert)\) time; memory |D| + 1 values
    /// empty: `Fenwick<0..0, Int>().all == 0`
    /// order: positions are the domain `D`
    /// traps: never
    /// example: `Fenwick<0..3, Int>().all == 0`
    pub fn new() -> Fenwick<D, T> where T: Zero = Fenwick(List.filled(D.count + 1, T.zero))

    /// A Fenwick tree holding the values of `a`, its sums in what `a`'s elements sum in
    /// (`Summand`): over `a: [V]1..=1e9` it holds `Int`s, never values of `1..=1e9` (R03.1.7).
    ///
    /// cost: \(O(\lvert D \rvert)\) time; memory |D| + 1 values
    /// empty: `domain V = 0..0; let a: [V]Int = []; Fenwick(a).all == 0`
    /// order: positions keep the domain `D` of `a`
    /// traps: never
    /// example: `Fenwick([1, 2, 3]).all == 6`
    /// example: `domain V = 0..2; let a: [V]1..=1e9 = [1e9, 1e9]; Fenwick(a).all == 2e9`
    pub fn new<S: Summand>(a: [D]S) -> Fenwick<D, S.Sum> where S.Sum: Add + Sub:
        var t: List<S.Sum> = List.filled(D.count + 1, S.none)
        for i in D:
            let p = i.ord + 1
            t[p] = t[p] + a[i].widen()
            let q = p + (p & -p)
            if q <= D.count: t[q] = t[q] + t[p]
        Fenwick(t)

    /// Add `x` to the value at position `i`: `a[i] += x`.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// traps: when `i` is outside `D`
    /// example: `var f = Fenwick([1, 2, 3]); f.add(0, 5); f.fold(0..2) == 8`
    @lint(
        hand_rolled_range_tree,
        from: "while i <= n:\n    t[i] += x\n    i += i & -i",
        to: "t.add(i, x)",
        holes: "n, t",
    )
    @lint(
        hand_rolled_range_tree,
        from: "while i < n:\n    t[i] += x\n    i = i | (i + 1)",
        to: "t.add(i, x)",
        holes: "n, t",
    )
    pub fn add(mut self, i: D, x: T):
        var p = i.ord + 1
        while p < t.len:
            t[p] += x
            p += p & -p

    /// The sum of every position left of the cut `b`. For a position `v`, `prefix(v.r)`
    /// includes `v` and `prefix(v.l)` does not; the start cut gives zero.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// traps: never (`b` is a cut of `D` by type)
    /// example: `Fenwick([1, 2, 3]).prefix((0..2).r) == 3`
    /// example: `Fenwick([1, 2, 3]).prefix((0..0).r) == 0`
    @lint(
        hand_rolled_range_tree,
        from: "while b > 0:\n    s += t[b]\n    b -= b & -b",
        to: "s += t.prefix(b)",
        holes: "s, t",
    )
    pub fn prefix(self, b: Cut<D>) -> T where T: Zero:
        var p = b.ord
        var acc = T.zero
        while p > 0:
            acc = acc + t[p]
            p -= p & -p
        acc

    /// The sum over the positions of `r`: `prefix(r.r) - prefix(r.l)`. Accepts every range form
    /// (`l..r`, `l..=r`, `..i`, `i..`).
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// empty: `Fenwick([1, 2, 3]).fold(2..2) == 0`
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `Fenwick([1, 2, 3]).fold(1..3) == 5`
    /// example: `Fenwick([1, 2, 3]).fold(2..2) == 0`
    @aka(sum)
    pub fn fold(self, r: Range<D>) -> T where T: Zero:
        self.prefix(r.r) - self.prefix(r.l)

    /// The smallest cut `b` with `prefix(b) >= target`, by binary lifting over the tree;
    /// `None` when even the whole sum is below `target`.
    ///
    /// A `target <= 0` gives the start cut. Correct only when every value is non-negative (prefix
    /// sums non-decreasing).
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// ties: `Fenwick([1, 0, 2]).first_ge(1) == Some((0..1).r)`
    /// traps: never (negative values give an unspecified cut, not a trap)
    /// example: `Fenwick([1, 2, 3]).first_ge(3) == Some((0..2).r)`
    /// example: `Fenwick([1, 2, 3]).first_ge(7) == None`
    /// example: `Fenwick([1, 2, 3]).first_ge(0) == Some((0..0).r)`
    pub fn first_ge(self, target: T) -> ?Cut<D> where T: Ord + Zero:
        if target <= T.zero: return D.cuts.nth(0)
        var p = 0
        var rest = target
        var step = bit_ceil(D.count + 1) / 2
        while step > 0:
            if p + step <= D.count:
                // The walk is a binary search, so it is wrong once a block sums below zero.
                assert t[p + step] >= T.zero, "`first_ge` and `kth` need non-negative values"
                if t[p + step] < rest:
                    p += step
                    rest -= t[p]
            step /= 2
        if p == D.count: None else: D.cuts.nth(p + 1)

    /// The `k`-th item counting from 1, when position `d` holds `a[d]` items: the first `d` with
    /// `prefix(d.r) >= k`, or `None` when fewer than `k` items exist in total. Positions with value
    /// zero are never returned. For non-negative values.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// ties: `Fenwick([1, 0, 2]).kth(1) == Some(0)`
    /// traps: when `k < 1` (negative values give an unspecified position, not a trap)
    /// example: `Fenwick([1, 0, 2]).kth(2) == Some(2)`
    /// example: `Fenwick([1, 0, 2]).kth(1) == Some(0)`
    /// example: `Fenwick([1, 0, 2]).kth(4) == None`
    pub fn kth(self, k: 1..) -> ?D where T: Ord + Zero + FromInt:
        assert k >= 1, "`kth` counts from 1"
        let b = self.first_ge(T.from_int(k))
        if b == None: None else: b!.l

    /// The current value at position `i`: `sum(i..=i)`.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// traps: when `i` is outside `D`
    /// example: `Fenwick([1, 2, 3]).get(1) == 2`
    pub fn get(self, i: D) -> T where T: Zero:
        self.prefix(i.r) - self.prefix(i.l)

    /// Assign `a[i] = x`, by adding the difference `x - get(i)`; also the write-through place for
    /// `f[i] = x`.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// traps: when `i` is outside `D`
    /// example: `var f = Fenwick([1, 2, 3]); f.set(1, 5); f.all == 9`
    pub fn set(mut self, i: D, x: T) where T: Zero:
        self.add(i, x - self.get(i))

    /// The sum of every position of `D`, kept current by `add`, `set` and `clear`.
    ///
    /// cost: \(O(1)\)
    /// empty: `Fenwick<0..0, Int>().all == 0`
    /// traps: never
    /// example: `Fenwick([1, 2, 3]).all == 6`
    @get pub fn all(self) -> T where T: Zero:
        self.prefix(D.cuts.nth(D.count))

    /// The sum of every position right of the cut `b`: `all - prefix(b)`. The end cut gives zero.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// traps: never
    /// example: `Fenwick([1, 2, 3]).suffix((0..1).r) == 5`
    /// example: `Fenwick([1, 2, 3]).suffix((0..3).r) == 0`
    pub fn suffix(self, b: Cut<D>) -> T where T: Zero:
        self.all - self.prefix(b)

    /// The smallest cut `b` with `prefix(b) > target`, or `None` when the whole sum is at most
    /// `target`. For non-negative values.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// ties: `Fenwick([1, 0, 2]).first_gt(0) == Some((0..1).r)`
    /// traps: never (negative values give an unspecified cut, not a trap)
    /// example: `Fenwick([1, 2, 3]).first_gt(3) == Some((0..3).r)`
    /// example: `Fenwick([1, 2, 3]).first_gt(6) == None`
    pub fn first_gt(self, target: T) -> ?Cut<D> where T: Ord + Zero:
        if target < T.zero: return D.cuts.nth(0)
        var p = 0
        var rest = target
        var step = bit_ceil(D.count + 1) / 2
        while step > 0:
            if p + step <= D.count:
                assert t[p + step] >= T.zero, "`first_gt` needs non-negative values"
                if t[p + step] <= rest:
                    p += step
                    rest -= t[p]
            step /= 2
        if p == D.count: None else: D.cuts.nth(p + 1)

    /// Reset every value to zero, keeping the domain and the allocation.
    ///
    /// cost: \(O(\lvert D \rvert)\)
    /// traps: never
    /// example: `var f = Fenwick([1, 2, 3]); f.clear(); f.all == 0`
    pub fn clear(mut self) where T: Zero:
        for p in 0..t.len: t[p] = T.zero

/// Point add and rectangle sum on a grid. `add` and `sum` are \(O(\log R \cdot \log C)\);
/// memory is (R + 1) * (C + 1) values.
///
/// example: `var f = Fenwick2D<0..2, 0..3, Int>(); f.add(1, 2, 7); f.fold(0..2, 1..3) == 7`
pub struct Fenwick2D<R: Domain, C: Domain, T: Add + Sub>:
    t: List<T>

    /// An all-zero 2-D Fenwick tree over the grid `R` by `C`.
    ///
    /// cost: \(O(\lvert R \rvert \lvert C \rvert)\) time; memory (|R| + 1)(|C| + 1) values
    /// traps: never
    /// example: `Fenwick2D<0..2, 0..2, Int>().fold(0..2, 0..2) == 0`
    pub fn new() -> Fenwick2D<R, C, T> where T: Zero = Fenwick2D(
        List.filled((R.count + 1) * (C.count + 1), T.zero)
    )

    /// Add `x` to the cell `(r, c)`: `a[r, c] += x`.
    ///
    /// cost: \(O(\log \lvert R \rvert \log \lvert C \rvert)\)
    /// traps: when `r` is outside `R` or `c` is outside `C`
    /// example: `var f = Fenwick2D<0..2, 0..2, Int>(); f.add(1, 0, 5); f.fold(1..2, 0..1) == 5`
    pub fn add(mut self, r: R, c: C, x: T):
        var p = r.ord + 1
        while p <= R.count:
            var q = c.ord + 1
            while q <= C.count:
                t[p * (C.count + 1) + q] += x
                q += q & -q
            p += p & -p

    fn corner(self, r: Int, c: Int) -> T where T: Zero:
        var acc = T.zero
        var p = r
        while p > 0:
            var q = c
            while q > 0:
                acc = acc + t[p * (C.count + 1) + q]
                q -= q & -q
            p -= p & -p
        acc

    /// The sum over the rectangle `rows` by `cols`, by inclusion-exclusion over four prefixes.
    ///
    /// cost: \(O(\log \lvert R \rvert \log \lvert C \rvert)\)
    /// empty: `var f = Fenwick2D<0..2, 0..2, Int>(); f.add(0, 0, 1); [f.fold(0..0, 0..2), f.fold(0..2, 1..1)] == [0, 0]`
    /// traps: when a range of a non-empty rectangle reaches outside its domain
    /// example: `var f = Fenwick2D<0..2, 0..2, Int>(); f.add(0, 0, 1); f.add(1, 1, 2); f.fold(0..2, 1..2) == 2`
    /// example: `var f = Fenwick2D<0..2, 0..2, Int>(); f.add(0, 0, 1); f.fold(0..2, 1..1) == 0`
    pub fn fold(self, rows: Range<R>, cols: Range<C>) -> T where T: Zero:
        let r0 = rows.l.ord
        let r1 = rows.r.ord
        let c0 = cols.l.ord
        let c1 = cols.r.ord
        self.corner(r1, c1) - self.corner(r0, c1) - self.corner(r1, c0) + self.corner(r0, c0)

    /// The sum of every cell above the row cut `r` and left of the column cut `c`.
    ///
    /// cost: \(O(\log \lvert R \rvert \log \lvert C \rvert)\)
    /// traps: never
    /// example: `var f = Fenwick2D<0..2, 0..2, Int>(); f.add(0, 0, 1); f.add(1, 1, 2); f.prefix((0..1).r, (0..2).r) == 1`
    pub fn prefix(self, r: Cut<R>, c: Cut<C>) -> T where T: Zero:
        self.corner(r.ord, c.ord)

    /// The current value of the cell `(r, c)`.
    ///
    /// cost: \(O(\log \lvert R \rvert \log \lvert C \rvert)\)
    /// traps: when `r` is outside `R` or `c` is outside `C`
    /// example: `var f = Fenwick2D<0..2, 0..2, Int>(); f.add(1, 1, 2); f.get(1, 1) == 2`
    pub fn get(self, r: R, c: C) -> T where T: Zero:
        let p = r.ord
        let q = c.ord
        self.corner(
            p + 1,
            q + 1,
        ) - self.corner(p, q + 1) - self.corner(p + 1, q) + self.corner(p, q)

    /// Reset every cell to zero, keeping the domains and the allocation.
    ///
    /// cost: \(O(\lvert R \rvert \lvert C \rvert)\)
    /// traps: never
    /// example: `var f = Fenwick2D<0..2, 0..2, Int>(); f.add(1, 1, 2); f.clear(); f.get(1, 1) == 0`
    pub fn clear(mut self) where T: Zero:
        for p in 0..t.len: t[p] = T.zero

/// Range add and point get via a difference Fenwick tree.
/// `DualFenwick<D, Int>()` starts at zero and `DualFenwick<D, Int>(a)` from an array, in \(O(n)\).
/// `add` and `get` are \(O(\log n)\); memory is n + 1 values.
///
/// example: `var d = DualFenwick([1, 2, 3]); d.add(1..3, 4); d.get(2) == 7`
pub struct DualFenwick<D: Domain, T: Add + Sub>:
    t: List<T>

    /// A range-add, point-get Fenwick tree over `D`: all zeros, or holding the values of `a` when
    /// given. It stores differences, so `get(i)` is a prefix sum of them.
    ///
    /// cost: \(O(\lvert D \rvert)\) time; memory |D| + 1 values
    /// empty: `DualFenwick<0..0, Int>().get(0) == 0` (error E0902)
    /// order: positions keep the domain `D` (of `a`, when given)
    /// traps: never
    /// example: `DualFenwick([1, 2, 3]).get(2) == 3`
    pub fn new(a: ?[D]T = None) -> DualFenwick<D, T> where T: Zero + Clone:
        var f = DualFenwick(List.filled(D.count + 1, T.zero))
        if let init = a:
            var prev = T.zero
            for i in D:
                let diff = init[i] - prev
                prev = init[i].clone()
                let p = i.ord + 1
                f.t[p] += diff
                let q = p + (p & -p)
                if q <= D.count: f.t[q] += f.t[p]
        f

    fn add_at(mut self, p0: Int, x: T):
        var p = p0
        while p < t.len:
            t[p] += x
            p += p & -p

    /// Add `x` to every position of `r`.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// empty: `var d = DualFenwick([1, 2, 3]); d.add(1..1, 10); [d.get(0), d.get(1), d.get(2)] == [1, 2, 3]`
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `var d = DualFenwick([1, 2, 3]); d.add(0..2, 10); d.get(1) == 12`
    /// example: `var d = DualFenwick([1, 2, 3]); d.add(0..2, 10); d.get(2) == 3`
    pub fn add(mut self, r: Range<D>, x: T) where T: Zero:
        let (lo, hi) = r.ends
        if lo == hi: return
        self.add_at(lo + 1, x)
        self.add_at(hi + 1, T.zero - x)

    /// The current value at position `i`: its initial value plus every `x` added over a range
    /// containing `i`.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// traps: when `i` is outside `D`
    /// example: `var d = DualFenwick([1, 2, 3]); d.add(1..3, 5); d.get(1) == 7`
    pub fn get(self, i: D) -> T where T: Zero:
        var p = i.ord + 1
        var acc = T.zero
        while p > 0:
            acc = acc + t[p]
            p -= p & -p
        acc

    /// Reset every value to zero, keeping the domain and the allocation.
    ///
    /// cost: \(O(\lvert D \rvert)\)
    /// traps: never
    /// example: `var d = DualFenwick([1, 2, 3]); d.clear(); d.get(0) == 0`
    pub fn clear(mut self) where T: Zero:
        for p in 0..t.len: t[p] = T.zero

/// Range add and range sum over `Int` with two difference Fenwick trees (`d[i]` and
/// `i * d[i]`): `RangeFenwick<D>()` starts at zero and `RangeFenwick<D>(a)` from an array.
/// `add`, `prefix` and `fold` are \(O(\log n)\); memory is 3(n + 1) values. Smaller constants than a
/// `LazySegTree` over `AddSum`.
///
/// example: `var f = RangeFenwick([1, 2, 3]); f.add(0..2, 4); f.fold(0..3) == 14`
pub struct RangeFenwick<D: Domain>:
    base: List<Int>
    b1: List<Int>
    b2: List<Int>

    /// A range-add, range-sum tree over `D`: all zeros, or holding the values of `a` when given.
    ///
    /// cost: \(O(\lvert D \rvert)\) time; memory 3(|D| + 1) values
    /// empty: `RangeFenwick<0..0>().fold(0..0) == 0`
    /// order: positions keep the domain `D` (of `a`, when given)
    /// traps: never
    /// example: `RangeFenwick([1, 2, 3]).fold(0..3) == 6`
    /// example: `RangeFenwick<0..3>().fold(0..3) == 0`
    pub fn new(a: ?[D]Int = None) -> RangeFenwick<D>:
        var base = List.filled(D.count + 1, 0)
        if let init = a:
            for i in D: base[i.ord + 1] = base[i.ord] + init[i]
        RangeFenwick(base, List.filled(D.count + 1, 0), List.filled(D.count + 1, 0))

    fn bump(mut self, p0: Int, x: Int):
        var p = p0 + 1
        while p <= D.count:
            b1[p] += x
            b2[p] += x * p0
            p += p & -p

    /// Add `x` to every position of `r`.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// empty: `var f = RangeFenwick([1, 2, 3]); f.add(1..1, 10); f.fold(0..3) == 6`
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `var f = RangeFenwick([1, 2, 3]); f.add(0..2, 10); f.fold(0..3) == 26`
    /// example: `var f = RangeFenwick([1, 2, 3]); f.add(1..3, 5); f.fold(2..3) == 8`
    pub fn add(mut self, r: Range<D>, x: Int):
        let lo = r.l.ord
        let hi = max(lo, r.r.ord)
        self.bump(lo, x)
        self.bump(hi, -x)

    /// The sum of every position left of the cut `b`, adds included.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// traps: never (`b` is a cut of `D` by type)
    /// example: `var f = RangeFenwick([1, 2, 3]); f.add(0..3, 1); f.prefix((0..2).r) == 5`
    pub fn prefix(self, b: Cut<D>) -> Int:
        let k = b.ord
        var s1 = 0
        var s2 = 0
        var p = k
        while p > 0:
            s1 += b1[p]
            s2 += b2[p]
            p -= p & -p
        base[k] + s1 * k - s2

    /// The sum over the positions of `r`.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// empty: `RangeFenwick([1, 2, 3]).fold(2..2) == 0`
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `var f = RangeFenwick([1, 2, 3]); f.add(1..2, 4); f.fold(1..3) == 9`
    /// example: `RangeFenwick([1, 2, 3]).fold(2..2) == 0`
    pub fn fold(self, r: Range<D>) -> Int:
        self.prefix(r.r) - self.prefix(r.l)

    /// Reset every value to zero, keeping the domain and the allocation.
    ///
    /// cost: \(O(\lvert D \rvert)\)
    /// traps: never
    /// example: `var f = RangeFenwick([1, 2, 3]); f.clear(); f.fold(0..3) == 0`
    pub fn clear(mut self):
        for p in 0..base.len:
            base[p] = 0
            b1[p] = 0
            b2[p] = 0

/// Point xor and range xor: `XorFenwick<D, T>()` starts at zero and `XorFenwick<D, T>(a)` from an
/// array, in \(O(n)\). `flip`, `prefix` and `xor` are \(O(\log n)\); memory is n + 1 values. `^` is its
/// own inverse, so a range is one prefix xored with another.
///
/// example: `XorFenwick([3, 1, 3]).xor(0..3) == 1`
pub struct XorFenwick<D: Domain, T: BitXor>:
    t: List<T>

    /// A xor Fenwick tree over `D`: all zeros, or holding the values of `a` when given.
    ///
    /// cost: \(O(\lvert D \rvert)\) time; memory |D| + 1 values
    /// empty: `XorFenwick<0..0, Int>().xor(0..0) == 0`
    /// order: positions keep the domain `D` (of `a`, when given)
    /// traps: never
    /// example: `XorFenwick([1, 2, 4]).xor(0..3) == 7`
    pub fn new(a: ?[D]T = None) -> XorFenwick<D, T> where T: Zero:
        var t = List.filled(D.count + 1, T.zero)
        if let init = a:
            for i in D:
                let p = i.ord + 1
                t[p] ^= init[i]
                let q = p + (p & -p)
                if q <= D.count: t[q] = t[q] ^ t[p]
        XorFenwick(t)

    /// Xor `x` into the value at position `i`: `a[i] ^= x`.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// traps: when `i` is outside `D`
    /// example: `var f = XorFenwick([1, 2, 4]); f.add(1, 2); f.xor(0..3) == 5`
    pub fn add(mut self, i: D, x: T):
        var p = i.ord + 1
        while p < t.len:
            t[p] ^= x
            p += p & -p

    /// The xor of every position left of the cut `b`.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// traps: never (`b` is a cut of `D` by type)
    /// example: `XorFenwick([1, 2, 4]).prefix((0..2).r) == 3`
    @lint(
        hand_rolled_range_tree,
        from: "while b > 0:\n    s += t[b]\n    b -= b & -b",
        to: "s += t.prefix(b)",
        holes: "s, t",
    )
    pub fn prefix(self, b: Cut<D>) -> T where T: Zero:
        var p = b.ord
        var acc = T.zero
        while p > 0:
            acc = acc ^ t[p]
            p -= p & -p
        acc

    /// The xor over the positions of `r`.
    ///
    /// cost: \(O(\log \lvert D \rvert)\)
    /// empty: `XorFenwick([1, 2, 4]).xor(2..2) == 0`
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `XorFenwick([1, 2, 4]).xor(1..3) == 6`
    /// example: `XorFenwick([1, 2, 4]).xor(2..2) == 0`
    pub fn xor(self, r: Range<D>) -> T where T: Zero:
        self.prefix(r.r) ^ self.prefix(r.l)

/// \(O(n \log n)\) space. Offline coordinate-compressed 2D Fenwick tree (KACTL `FT2`):
/// register all update coordinates with `add_point`, call `build()`, then run `add` and `sum`
/// in \(O(\log^2 n)\).
fn lower_bound(a: List<Int>, x: Int) -> Int:
    let lo = a.first_ge(x) ?? a.len
    lo

///
/// example: `var f = SparseFenwick2D<Int>(); f.add_point(4, 8); f.build(); f.add(4, 8, 5); f.fold(0..5, 0..9) == 5`
pub struct SparseFenwick2D<T: Add + Sub>:
    var n: Len
    pts: List<(Int, Int)>
    var xs: List<Int>
    var ys: List<List<Int>>
    var ft: List<List<T>>
    var built: Bool

    /// An empty offline 2-D Fenwick builder. Use it in two phases: register every point that will
    /// ever be updated with `add_point`, call `build` once, then use `add` and `sum`.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var f = SparseFenwick2D<Int>(); f.build(); f.fold(0..10, 0..10) == 0`
    pub fn new() -> SparseFenwick2D<T>:
        SparseFenwick2D(0, [], [], [], [], false)

    /// Register the point `(x, y)` as a future `add` target. Registering a point twice is harmless.
    ///
    /// cost: \(O(1)\) amortized
    /// traps: after `build`
    /// example: `var f = SparseFenwick2D<Int>(); f.add_point(5, 7); f.add_point(5, 7); f.build(); f.add(5, 7, 3); f.fold(0..10, 0..10) == 3`
    pub fn add_point(mut self, x: Int, y: Int):
        assert not built, "`add_point` after `build`"
        pts.push((x, y))

    /// Compress the registered `x` coordinates, and per `x` bucket the `y` coordinates it can
    /// receive, and allocate the bucket trees at zero. Ends the registration phase.
    ///
    /// cost: \(O(n \log n)\) for `n` registered points; memory \(O(n \log n)\)
    /// traps: when called a second time
    /// example: `var f = SparseFenwick2D<Int>(); f.add_point(1, 2); f.build(); f.fold(1..2, 2..3) == 0`
    pub fn build(mut self) where T: Zero:
        assert not built, "`build` called twice"
        built = true
        var all_x: List<Int> = [x for (x, _) in pts]
        xs = all_x.sorted().deduped()
        n = xs.len
        ys = List.filled(n + 1, [])
        for (x, y) in pts:
            var i = lower_bound(xs, x) + 1
            while i <= n:
                ys[i].push(y)
                i += i & -i
        ft = List.filled(n + 1, [])
        for i in 0..=n:
            ys[i] = ys[i].sorted().deduped()
            ft[i] = List.filled(ys[i].len + 1, T.zero)

    /// Add `v` at the registered point `(x, y)`.
    ///
    /// cost: \(O(\log^2 n)\)
    /// traps: before `build`, or when `(x, y)` was never registered
    /// example: `var f = SparseFenwick2D<Int>(); f.add_point(1, 2); f.add_point(3, 4); f.build(); f.add(1, 2, 5); f.add(3, 4, 7); f.fold(0..2, 0..10) == 5`
    pub fn add(mut self, x: Int, y: Int, v: T):
        assert built, "`add` before `build`"
        var i = lower_bound(xs, x)
        assert i < n and xs[i] == x, "`add` at a point that was never registered"
        i += 1
        while i <= n:
            var j = lower_bound(ys[i], y)
            assert j < ys[i].len and ys[i][j] == y, "`add` at a point that was never registered"
            j += 1
            while j <= ys[i].len:
                ft[i][j] += v
                j += j & -j
            i += i & -i

    fn corner(self, x: Int, y: Int) -> T where T: Zero:
        var acc = T.zero
        var i = lower_bound(xs, x)
        while i > 0:
            var j = lower_bound(ys[i], y)
            while j > 0:
                acc = acc + ft[i][j]
                j -= j & -j
            i -= i & -i
        acc

    /// The total added at registered points with `x` in `xs` and `y` in `ys`. The ranges are over
    /// raw coordinates; points outside them, or never registered, contribute nothing.
    ///
    /// cost: \(O(\log^2 n)\)
    /// empty: `var f = SparseFenwick2D<Int>(); f.add_point(1, 2); f.build(); f.add(1, 2, 5); [f.fold(1..1, 0..10), f.fold(0..10, 2..2)] == [0, 0]`
    /// traps: before `build`
    /// example: `var f = SparseFenwick2D<Int>(); f.add_point(1, 2); f.add_point(3, 4); f.build(); f.add(1, 2, 5); f.add(3, 4, 7); f.fold(0..10, 3..5) == 7`
    /// example: `var f = SparseFenwick2D<Int>(); f.add_point(1, 2); f.build(); f.add(1, 2, 5); f.fold(2..2, 0..10) == 0`
    pub fn fold(self, xs: Range<Int>, ys: Range<Int>) -> T where T: Zero:
        assert built, "`fold` before `build`"
        if xs.start >= xs.end or ys.start >= ys.end: return T.zero
        self.corner(Int(xs.end), Int(ys.end)) -
            self.corner(Int(xs.start), Int(ys.end)) -
            self.corner(Int(xs.end), Int(ys.start)) +
            self.corner(Int(xs.start), Int(ys.start))

@test
fn sums_match_a_plain_array():
    domain V = 0..37
    var f = Fenwick<V, Int>()
    var a = List.filled(37, 0)
    var seed = 7
    for _ in 0..300:
        seed = (seed * 1103515245 + 12345) % 2147483648
        let (i, x) = (seed % 37, seed / 37 % 21 - 10)
        f.add(V(i), x)
        a[i] += x
        let lo = seed / 1000 % 37
        let hi = lo + seed / 100000 % (38 - lo)
        let want = sum(a[j] for j in lo..hi)
        assert f.fold(V.cuts.nth(lo)..V.cuts.nth(hi)) == want
        assert f.prefix(V.cuts.nth(hi)) == f.fold(V.cuts.nth(0)..V.cuts.nth(hi))
        assert f.get(V(i)) == a[i]

@test
fn empty_and_half_open_ranges():
    domain V = 0..5
    let a: [V]Int = [3, 1, 4, 1, 5]
    var f = Fenwick<V, Int>(a)
    assert f.fold(V(2)..V(2)) == 0
    assert f.fold(V(1)..V(3)) == 5
    assert f.fold(V(1)..=V(3)) == 6
    assert f.prefix(V.cuts.nth(0)) == 0
    assert f.suffix(V.cuts.nth(5)) == 0
    assert f.suffix(V.cuts.nth(3)) == 6
    f.set(V(4), 0)
    assert f.fold(V(0)..=V(4)) == 9
    domain E = 0..0
    let g = Fenwick<E, Int>()
    assert g.prefix(E.cuts.nth(0)) == 0

@test
fn first_ge_finds_the_kth():
    domain V = 0..8
    var f = Fenwick<V, Int>()
    for v in [1, 4, 4, 6]: f.add(V(v), 1)
    assert f.first_ge(1)!.l! == V(1)
    assert f.first_ge(3)!.l! == V(4)
    assert f.first_ge(4)!.l! == V(6)
    assert f.first_ge(5) == None
    assert f.kth(1) == V(1)
    assert f.kth(3) == V(4)
    assert f.kth(4) == V(6)
    assert f.kth(5) == None

@test
fn two_dimensions_match_a_plain_grid():
    domain R = 0..6
    domain C = 0..9
    var f = Fenwick2D<R, C, Int>()
    var g = List.filled(54, 0)
    var seed = 11
    for _ in 0..200:
        seed = (seed * 1103515245 + 12345) % 2147483648
        let (r, c, x) = (seed % 6, seed / 6 % 9, seed / 54 % 9 - 4)
        f.add(R(r), C(c), x)
        g[r * 9 + c] += x
        let (r0, c0) = (seed / 1000 % 6, seed / 7000 % 9)
        let (r1, c1) = (r0 + seed / 70000 % (7 - r0), c0 + seed / 700000 % (10 - c0))
        var want = 0
        for i in r0..r1:
            for j in c0..c1: want += g[i * 9 + j]
        assert f.fold(R.cuts.nth(r0)..R.cuts.nth(r1), C.cuts.nth(c0)..C.cuts.nth(c1)) == want
        assert f.get(R(r), C(c)) == g[r * 9 + c]

@test
fn xor_matches_a_plain_array():
    domain I = 0..12
    var f = Fenwick<I, XorTag>()
    var a: [I]Int = 0
    for _ in 0..300:
        let i = I(rand(0, 11))
        let x = rand(0, 1023)
        f.add(i, XorTag(x))
        a[i] ^= x
        let l = rand(0, 12)
        let r = rand(l, 12)
        var want = 0
        for k in l..r: want ^= a[I(k)]
        assert f.fold(I.cuts.nth(l)..I.cuts.nth(r)).v == want

struct XorTag(v: Int)

impl Zero for XorTag:
    @get fn zero() -> XorTag = XorTag(0)

impl Add for XorTag:
    fn add(a, b) = XorTag(a.v ^ b.v)

impl Sub for XorTag:
    fn sub(a, b) = XorTag(a.v ^ b.v)

@test
fn dual_and_range_fenwick_match_brute():
    domain V = 0..23
    var f = DualFenwick<V, Int>()
    var a = List.filled(23, 0)
    var seed = 5
    for _ in 0..300:
        seed = (seed * 1103515245 + 12345) % 2147483648
        let lo = seed % 23
        let hi = lo + seed / 23 % (24 - lo)
        let x = seed / 1000 % 15 - 7
        f.add(V.cuts.nth(lo)..V.cuts.nth(hi), x)
        for j in lo..hi: a[j] += x
        let i = seed / 100000 % 23
        assert f.get(V(i)) == a[i]

impl Show for Fenwick<D: Ordered, T: Add + Sub + Zero + Show>:
    /// The current values in key order, space-separated.
    ///
    /// example: `"{Fenwick([1, 2, 3])}" == "1 2 3"`
    fn show(f):
        var out = ""
        for i in D:
            if not out.is_empty: out += " "
            out += "{f.get(i)}"
        out

impl Show for Fenwick2D<R: Domain, C: Domain, T: Add + Sub + Zero + Show>:
    /// The current grid, one row of values per line.
    ///
    /// example: `domain R = 0..2; domain C = 0..2; var f = Fenwick2D<R, C, Int>(); f.add(R(1), C(0), 5); "{f}" == "0 0\n5 0"`
    fn show(f):
        var out = ""
        for r in R:
            if not out.is_empty: out += "\n"
            var row = ""
            for c in C:
                if not row.is_empty: row += " "
                row += "{f.get(r, c)}"
            out += row
        out

impl Show for DualFenwick<D: Domain, T: Add + Sub + Zero + Show>:
    /// The current values in key order, space-separated.
    ///
    /// example: `var d = DualFenwick([1, 2, 3]); d.add(1..3, 5); "{d}" == "1 7 8"`
    fn show(f):
        var out = ""
        for i in D:
            if not out.is_empty: out += " "
            out += "{f.get(i)}"
        out

impl Show for RangeFenwick<D: Domain>:
    /// The current values in key order, space-separated.
    ///
    /// example: `var f = RangeFenwick([1, 2, 3]); f.add(0..2, 4); "{f}" == "5 6 3"`
    fn show(f):
        var out = ""
        for i in D:
            if not out.is_empty: out += " "
            out += "{f.fold(i..=i)}"
        out

impl Show for XorFenwick<D: Domain, T: BitXor + Zero + Show>:
    /// The current values in key order, space-separated.
    ///
    /// example: `var f = XorFenwick([1, 2, 3]); f.add(2, 1); "{f}" == "1 2 2"`
    fn show(f):
        var out = ""
        for i in D:
            if not out.is_empty: out += " "
            out += "{f.xor(i..=i)}"
        out

impl Show for SparseFenwick2D<T: Add + Sub + Zero + Show>:
    /// Each added point as `x y: value`, comma-separated; before `build`, the points alone.
    ///
    /// example: `var f = SparseFenwick2D<Int>(); f.add_point(1, 2); f.build(); f.add(1, 2, 7); "{f}" == "1 2: 7"`
    fn show(f):
        var out = ""
        for (x, y) in f.pts:
            if not out.is_empty: out += ", "
            out += if f.built: "{x} {y}: {f.fold(x..x + 1, y..y + 1)}" else: "{x} {y}"
        out

@test
fn a_power_of_two_domain_builds_its_last_node():
    assert Fenwick([1, 2, 3, 4]).all == 10
    assert DualFenwick([1, 2, 3, 4]).get(3) == 4
    assert XorFenwick([1, 2, 4, 8]).xor(0..4) == 15

@test
fn first_gt_walks_a_zero_block_and_stops_at_the_end():
    assert Fenwick([0, 0, 1]).first_gt(0) == Some((0..3).r)
    assert Fenwick([1, 1, 1, 1]).first_gt(4) == None

@test
fn empty_and_reversed_range_adds_change_nothing():
    domain V = 0..5
    var r = RangeFenwick<V>()
    r.add(V.cuts.nth(3)..V.cuts.nth(1), 4)
    r.add(V.cuts.nth(2)..V.cuts.nth(2), 4)
    r.add(V.cuts.nth(5)..V.cuts.nth(5), 4)
    assert r.fold(V.cuts.nth(0)..V.cuts.nth(5)) == 0
    r.add(V.cuts.nth(4)..V.cuts.nth(5), 2)
    assert r.fold(V.cuts.nth(0)..V.cuts.nth(5)) == 2
    var d = DualFenwick<V, Int>()
    d.add(V.cuts.nth(4)..V.cuts.nth(5), 3)
    assert d.get(V(4)) == 3 and d.get(V(3)) == 0

@test
fn an_empty_sparse_fold_is_zero_even_over_infinities():
    var f = SparseFenwick2D<F64>()
    f.add_point(1, 1)
    f.build()
    f.add(1, 1, 1.0 / 0.0)
    assert f.fold(5..5, 3..10).abs < 1e-9 and f.fold(3..5, 3..3).abs < 1e-9

/// A Fenwick tree folds with `+`, which commutes, so a path read backwards is the same sum.
impl<D: Ordered, T: Add + Sub + Zero> RangeFold<D, T> for Fenwick<D, T>:
    @get fn monoid(self) -> Monoid<T> = Monoid(T.zero, (a, b) => a + b, x => x)
    fn fold(self, r: Range<D>) -> T = self.fold(r)

impl Inspect for Fenwick<D: Ordered, T: Add + Sub + Zero + Inspect>:
    fn inspect(self, mut out: Str, fmt: Fmt):
        out.append("Fenwick(n={D.count}, values=[")
        for i in 0..min(D.count, 16):
            if i > 0: out.append(", ")
            self.get(D.nth(i)).inspect(mut out, fmt)
        if D.count > 16: out.append(", ...")
        out.append("])")
