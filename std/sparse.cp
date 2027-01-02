//! Sparse table: \(O(1)\) range folds of a fixed array (range minimum query, RMQ).
//!
//! start: `SparseTable`, `DisjointSparseTable`, `LinearRmq`, `SparseTable.fold`
//! example: `SparseTable(min, [3, 1, 4]).fold(0..3) == 1`
use std.list.{raw_list}
use std.math.{gcd, bit_width}
use std.range.{Len, ends}
use std.raw.{raw_cap, raw_set}
use std.seq.{sum}

// Level k contains n + 1 - 2^k windows. Summing all preceding lengths
// gives its starting position, including the end of the last level.
fn windows_before(n: Int, k: Int) -> Int = k * (n + 1) - ((1 << k) - 1)

/// `SparseTable<V, Int>(min, a)`: built in \(O(n \log n)\) time and memory, `fold` is \(O(1)\).
/// The operation must be associative and idempotent (`op(a, a) == a`): `min`, `max`, `gcd`,
/// `&`, `|`, or any custom `(T, T) -> T` — no identity is required because `fold` asserts
/// the range is non-empty and returns `T` directly. Sums are not idempotent; use `Fenwick` or `prefix` for those.
///
/// example: `SparseTable(min, [3, 1, 4]).fold(0..3) == 1`
pub struct SparseTable<D: Domain, T>(op: (T, T) -> T):
    n: Len
    table: List<T>

    /// Build a sparse table for the idempotent, associative `op` over the values of `a`.
    ///
    /// Level `k` holds the fold of every window of length `2^k`, so any non-empty range is the fold
    /// of two overlapping windows. The table copies `a` and keeps its domain `D`.
    ///
    /// An empty `a` builds an empty table; every `fold` on it traps.
    ///
    /// cost: \(O(\lvert D \rvert \log \lvert D \rvert)\) time and memory, `op` called \(O(\lvert D \rvert \log \lvert D \rvert)\) times
    /// empty: `let a: List<Int> = []; SparseTable(min, a).try_fold(0..0) == None`
    /// order: the table keeps the domain `D` of `a`
    /// traps: never (a non-idempotent or non-associative `op` gives unspecified folds; check with `idempotent`)
    /// example: `SparseTable(min, [3, 1, 4]).fold(0..3) == 1`
    pub fn new(var op: (T, T) -> T, a: [D]T) -> SparseTable<D, T> where T: Clone:
        let n = D.count
        if n == 0: return SparseTable(op, 0, [])
        let levels = bit_width(n)
        let size = windows_before(n, levels)
        var table = raw_cap<T>(size)
        for p in D: raw_set(mut table, p.ord, a[p].clone())
        var k = 1
        var w = 1
        while k < levels:
            let prev_off = windows_before(n, k - 1)
            let off = windows_before(n, k)
            let lim = n - 2 * w + 1
            var i = 0
            while i < lim:
                let value = op(table[prev_off + i], table[prev_off + i + w])
                raw_set(mut table, off + i, value)
                i += 1
            w *= 2
            k += 1
        SparseTable(op, n, raw_list(table, size))

    /// The fold of `op` over the positions of the non-empty range `r`, as two overlapping
    /// power-of-two windows combined with one `op` call.
    ///
    /// Use `try_fold` when `r` may be empty.
    ///
    /// cost: \(O(1)\)
    /// empty: `SparseTable(min, [3, 1, 4]).fold(1..1) == 0` (traps R0401)
    /// traps: when `r` is empty or reaches outside `D`
    /// example: `SparseTable(max, [3, 1, 4]).fold(0..2) == 3`
    /// example: `SparseTable(min, [3, 1, 4]).fold(1..2) == 1`
    pub fn fold(self, r: Range<D>) -> T:
        let lo = r.l.ord
        let hi = r.r.ord
        assert lo < hi
        let k = bit_width(hi - lo) - 1
        let off = windows_before(n, k)
        unchecked: return op(table[off + lo], table[off + hi - (1 << k)])

    /// The fold of `r` like `fold`, or `None` when `r` is empty.
    ///
    /// cost: \(O(1)\)
    /// empty: `SparseTable(min, [3, 1, 4]).try_fold(1..1) == None`
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `SparseTable(min, [3, 1, 4]).try_fold(1..1) == None`
    /// example: `SparseTable(min, [3, 1, 4]).try_fold(1..3) == Some(1)`
    pub fn try_fold(self, r: Range<D>) -> ?T:
        if r.is_empty: return None
        Some(self.fold(r))

    /// The original value at position `i` (level 0 of the table).
    ///
    /// cost: \(O(1)\)
    /// traps: when `i` is outside `D`
    /// example: `SparseTable(min, [3, 1, 4]).get(2) == 4`
    pub fn get(self, i: D) -> lends T:
        unchecked: return table[i.ord]

    /// The fold of every position of `D`; `fold(D.all)`.
    ///
    /// cost: \(O(1)\)
    /// empty: `let a: List<Int> = []; SparseTable(min, a).all == 0` (traps R0401)
    /// traps: when `D` is empty
    /// example: `SparseTable(gcd, [4, 6, 10]).all == 2`
    @get pub fn all(self) -> T:
        assert n > 0
        let k = bit_width(n) - 1
        let off = windows_before(n, k)
        unchecked: return op(table[off], table[off + n - (1 << k)])

/// Whether `op(x, x) == x` for every sample `x` in `xs`: the law a sparse table needs on top of
/// associativity. A sample check, not a proof; associativity is not tested.
///
/// cost: \(O(n)\) calls of `op`
/// empty: `let xs: List<Int> = []; idempotent(max, xs) == true`
/// order: samples are checked in list order; the first failure decides
/// traps: never (`op` may trap)
/// example: `idempotent(max, [1, 5]) == true`
/// example: `idempotent((a, b) => a + b, [0, 1]) == false`
pub fn idempotent<T: Eq>(op: (T, T) -> T, xs: List<T>) -> Bool:
    for x in xs:
        if op(x, x) != x: return false
    true

/// Disjoint sparse table: \(O(n \log n)\) build and memory, \(O(1)\) range fold for ANY associative
/// operation — no idempotence and no inverse required (matrix products, `Mod<P>` products,
/// `MaxSub`, string concatenation). Asserts `not r.is_empty`.
///
/// example: `DisjointSparseTable((a, b) => a + b, [1, 2, 4, 8]).fold(1..4) == 14`
pub struct DisjointSparseTable<D: Domain, T>(op: (T, T) -> T):
    n: Len
    offsets: List<Int>
    table: List<T>

    /// Build a disjoint sparse table for the associative `op` over `a`.
    ///
    /// Each level splits the domain into blocks and stores folds outward from each block's middle,
    /// so a range is answered by combining one suffix fold and one prefix fold; no idempotence,
    /// identity or inverse is needed.
    ///
    /// An empty `a` builds an empty table; every `fold` on it traps.
    ///
    /// cost: \(O(\lvert D \rvert \log \lvert D \rvert)\) time and memory, `op` called \(O(\lvert D \rvert \log \lvert D \rvert)\) times
    /// empty: `let a: List<Int> = []; DisjointSparseTable((x, y) => x + y, a).try_fold(0..0) == None`
    /// order: the table keeps the domain `D` of `a`; folds run in domain order
    /// traps: never (a non-associative `op` gives unspecified folds)
    /// example: `DisjointSparseTable((a, b) => a + b, [3, 1, 4]).fold(0..3) == 8`
    pub fn new(var op: (T, T) -> T, a: [D]T) -> DisjointSparseTable<D, T> where T: Clone:
        let n = D.count
        if n == 0: return DisjointSparseTable(op, 0, [], [])
        let levels = if n <= 1: 1 else: bit_width(n - 1)
        // A final block without a right half cannot contain a crossing query.
        // Omit it so every stored cell belongs to a prefix or suffix.
        var offsets = List.filled(levels, 0)
        var size = n
        for k in 1..levels:
            offsets[k] = size
            let half = 1 << k
            let tail = n % (2 * half)
            size += if tail <= half: n - tail else: n
        var table = raw_cap<T>(size)
        for p in D: raw_set(mut table, p.ord, a[p].clone())
        var k = 1
        var half = 2
        while k < levels:
            let off = offsets[k]
            var mid = half
            while mid < n:
                raw_set(mut table, off + mid - 1, table[mid - 1].clone())
                var i = mid - 2
                let lo_lim = mid - half
                while i >= lo_lim:
                    let value = op(table[i], table[off + i + 1])
                    raw_set(mut table, off + i, value)
                    i -= 1
                raw_set(mut table, off + mid, table[mid].clone())
                var j = mid + 1
                let hi = min(mid + half, n)
                while j < hi:
                    let value = op(table[off + j - 1], table[j])
                    raw_set(mut table, off + j, value)
                    j += 1
                mid += 2 * half
            half *= 2
            k += 1
        DisjointSparseTable(op, n, offsets, raw_list(table, size))

    /// The fold of `op` over the non-empty range `r`, left to right in domain order, so a
    /// non-commutative `op` sees its operands in position order.
    ///
    /// Use `try_fold` when `r` may be empty.
    ///
    /// cost: \(O(1)\), at most one `op` call
    /// empty: `DisjointSparseTable((a, b) => a + b, [3, 1, 4]).fold(1..1) == 0` (traps R0401)
    /// traps: when `r` is empty or reaches outside `D`
    /// example: `DisjointSparseTable((a, b) => a + b, [3, 1, 4]).fold(1..3) == 5`
    /// example: `DisjointSparseTable((a, b) => a, [7, 8, 9]).fold(1..3) == 8`
    pub fn fold(self, r: Range<D>) -> lends T:
        let lo = r.l.ord
        let hi = r.r.ord
        assert lo < hi
        let r1 = hi - 1
        if lo == r1:
            unchecked: return table[lo]
        let k = bit_width(lo ^ r1) - 1
        let off = offsets[k]
        unchecked: return op(table[off + lo], table[off + r1])

    /// The fold of `r` like `fold`, or `None` when `r` is empty.
    ///
    /// cost: \(O(1)\)
    /// empty: `DisjointSparseTable((a, b) => a + b, [3, 1, 4]).try_fold(2..2) == None`
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `DisjointSparseTable((a, b) => a + b, [3, 1, 4]).try_fold(2..2) == None`
    /// example: `DisjointSparseTable((a, b) => a + b, [3, 1, 4]).try_fold(0..2) == Some(4)`
    pub fn try_fold(self, r: Range<D>) -> lends ?T:
        if r.is_empty: return None
        Some(self.fold(r))

    /// The original value at position `i`.
    ///
    /// cost: \(O(1)\)
    /// traps: when `i` is outside `D`
    /// example: `DisjointSparseTable((a, b) => a + b, [3, 1, 4]).get(0) == 3`
    pub fn get(self, i: D) -> lends T:
        unchecked: return table[i.ord]

    /// The fold of every position of `D`, left to right; `fold(D.all)`.
    ///
    /// cost: \(O(1)\)
    /// empty: `let a: List<Int> = []; DisjointSparseTable((x, y) => x + y, a).all == 0` (traps R0401)
    /// traps: when `D` is empty
    /// example: `DisjointSparseTable((a, b) => a + b, [3, 1, 4]).all == 8`
    @get pub fn all(self) -> lends T:
        assert n > 0
        let r1 = n - 1
        if r1 == 0:
            unchecked: return table[0]
        let k = bit_width(r1) - 1
        let off = offsets[k]
        unchecked: return op(table[off], table[off + r1])

// All widths for a height form one block. Each width inside that block
// has one row per valid starting row and one column per valid start.
fn rectangle_level(h: Int, w: Int, widths: Int, kr: Int, kc: Int) -> Int =
    windows_before(h, kr) * widths + (h + 1 - (1 << kr)) * windows_before(w, kc)

/// \(O(\lvert R \rvert \cdot \lvert C \rvert \cdot \log \lvert R \rvert \cdot \log \lvert C \rvert)\) build and memory; \(O(1)\) rectangle fold for any associative,
/// idempotent operation (`min`, `max`, `gcd`, `&`, `|`).
///
/// example: `domain R = 0..2; domain C = 0..3; SparseTable2D(max, [R, C] (r, c) => r.ord + c.ord).fold(0..2, 0..3) == 3`
pub struct SparseTable2D<R: Domain, C: Domain, T>(op: (T, T) -> T):
    table: List<T>
    h: Int
    w: Int
    widths: Int

    fn at(self, kr: Int, kc: Int, i: Int, j: Int) -> Int:
        let off = rectangle_level(h, w, widths, kr, kc)
        off + i * (w + 1 - (1 << kc)) + j

    /// Build a 2-D sparse table for the idempotent, associative `op` over the grid `a`: one
    /// `SparseTable` level per power-of-two row height and column width. Keeps the domains `R`, `C`.
    ///
    /// cost: \(O(\lvert R \rvert \lvert C \rvert \log \lvert R \rvert \log \lvert C \rvert)\) time and memory
    /// empty: `SparseTable2D(min, [0, 0] (r, c) => r + c).fold(0..0, 0..0) == 0` (traps R0401)
    /// order: the table keeps the domains `R` and `C` of `a`
    /// traps: never (a non-idempotent `op` gives unspecified folds)
    /// example: `domain R = 0..2; domain C = 0..2; SparseTable2D(max, [R, C] (r, c) => r.ord * 2 + c.ord).fold(0..2, 0..2) == 3`
    pub fn new(var op: (T, T) -> T, a: [R, C]T) -> SparseTable2D<R, C, T> where T: Clone:
        let (h, w) = (R.count, C.count)
        if h == 0 or w == 0: return SparseTable2D(op, [], h, w, 0)
        let (lr, lc) = (bit_width(h), bit_width(w))
        let widths = windows_before(w, lc)
        let size = windows_before(h, lr) * widths
        var table = raw_cap<T>(size)
        for r in R:
            for c in C: raw_set(mut table, r.ord * w + c.ord, a[r, c].clone())
        for kr in 0..lr:
            for kc in 0..lc:
                if kr == 0 and kc == 0: continue
                // First double widths along a row, then double heights.
                let cols = w + 1 - (1 << kc)
                let src = if kr == 0: rectangle_level(h, w, widths, 0, kc - 1)
                    else: rectangle_level(h, w, widths, kr - 1, kc)
                let stride = if kr == 0: w + 1 - (1 << (kc - 1)) else: cols
                let step = if kr == 0: 1 << (kc - 1) else: cols << (kr - 1)
                let off = rectangle_level(h, w, widths, kr, kc)
                for i in 0..h - (1 << kr) + 1:
                    for j in 0..cols:
                        let p = src + i * stride + j
                        let value = op(table[p], table[p + step])
                        raw_set(mut table, off + i * cols + j, value)
        SparseTable2D(op, raw_list(table, size), h, w, widths)

    /// The fold of `op` over the rectangle `rows` by `cols`, both non-empty: four overlapping
    /// power-of-two blocks combined with `op`.
    ///
    /// `fold` traps when either range is empty; use `try_fold` when one may be.
    ///
    /// cost: \(O(1)\)
    /// empty: `SparseTable2D(min, [2, 2] (r, c) => r * 2 + c).fold(0..2, 1..1) == 0` (traps R0401)
    /// traps: when either range is empty or reaches outside its domain
    /// example: `domain R = 0..2; domain C = 0..2; SparseTable2D(min, [R, C] (r, c) => r.ord * 2 + c.ord).fold(R(1)..=R(1), C(0)..=C(1)) == 2`
    pub fn fold(self, rows: Range<R>, cols: Range<C>) -> T:
        let (r0, r1) = rows.ends
        let (c0, c1) = cols.ends
        assert r0 < r1 and c0 < c1, "`fold` needs a non-empty rectangle"
        let (kr, kc) = (bit_width(r1 - r0) - 1, bit_width(c1 - c0) - 1)
        let (i2, j2) = (r1 - (1 << kr), c1 - (1 << kc))
        op(
            op(table[self.at(kr, kc, r0, c0)], table[self.at(kr, kc, r0, j2)]),
            op(table[self.at(kr, kc, i2, c0)], table[self.at(kr, kc, i2, j2)]),
        )

    /// The rectangle fold like `fold`, or `None` when `rows` or `cols` is empty.
    ///
    /// cost: \(O(1)\)
    /// empty: `let t = SparseTable2D(min, [2, 2] (r, c) => r * 2 + c); t.try_fold(1..1, 0..2) == None and t.try_fold(0..2, 1..1) == None`
    /// traps: when a range reaches outside its domain on a non-empty rectangle
    /// example: `domain R = 0..2; domain C = 0..2; SparseTable2D(min, [R, C] (r, c) => r.ord * 2 + c.ord).try_fold(R(0)..=R(1), C(1)..C(1)) == None`
    /// example: `domain R = 0..2; domain C = 0..2; SparseTable2D(min, [R, C] (r, c) => r.ord * 2 + c.ord).try_fold(R(0)..=R(1), C(1)..=C(1)) == Some(1)`
    pub fn try_fold(self, rows: Range<R>, cols: Range<C>) -> ?T:
        let (r0, r1) = rows.ends
        let (c0, c1) = cols.ends
        if r0 >= r1 or c0 >= c1: None else: Some(self.fold(rows, cols))

    /// The original cell value `a[r, c]`.
    ///
    /// cost: \(O(1)\)
    /// traps: when `r` is outside `R` or `c` is outside `C`
    /// example: `domain R = 0..2; domain C = 0..2; SparseTable2D(min, [R, C] (r, c) => r.ord * 2 + c.ord).get(R(1), C(0)) == 2`
    pub fn get(self, r: R, c: C) -> lends T:
        table[r.ord * w + c.ord]

/// A static range min or max in \(O(1)\) per query after \(O(\lvert D \rvert)\) build and memory,
/// by block-of-64 bitmask RMQ (Four Russians): for \(O(1)\) LCA, or a static RMQ where
/// \(O(n \log n)\) space is too large.
///
/// example: `LinearRmq([7, 3, 5, 2]).argbest(0..3) == 1`
pub struct LinearRmq<D, T>(before: (T, T) -> Bool):
    n: Len
    /// The values it was built over: `a` itself, kept rather than copied.
    pub values: [D]T
    mask: List<U64>
    nb: Int
    top: List<Int>
    keys: Range<D>

    fn better(self, i: Int, j: Int) -> Int = if before(values[keys.nth(j)], values[keys.nth(i)]): j
        else: i

    fn in_block(self, l: Int, r: Int) -> Int:
        let base = l - l % 64
        let m = mask[r] & ~((U64(1) << (l - base)) - U64(1))
        base + bit_width(m & (~m + U64(1))) - 1

    /// Build a linear-space range-best structure over `a`, where `before(x, y)` means `x` is better
    /// than `y` (default `<`, so the best is the minimum).
    ///
    /// Blocks of 64 positions carry a sparse table over block bests and an in-block bitmask stack,
    /// so queries never scan.
    ///
    /// An empty `a` builds an empty structure; `argbest` and `best` on it trap.
    ///
    /// cost: \(O(\lvert D \rvert)\) time and memory
    /// empty: `let a: List<Int> = []; LinearRmq(a).argbest(0..0) == 0` (traps R0401)
    /// order: the structure keeps the domain `D` of `a`
    /// traps: never (`before` must be a strict weak order, or results are unspecified)
    /// example: `LinearRmq([3, 1, 4]).best(0..3) == 1`
    pub fn new(var a: [D]T, var before: (T, T) -> Bool = (x, y) => x < y) -> LinearRmq<D, T>:
        let n = a.len
        let nb = (n + 63) / 64
        let keys = a.keys
        var q = LinearRmq<D, T>(before, n, a, List.filled(n, U64(0)), nb, [], keys)
        q.top.reserve(nb * max(bit_width(nb), 1))
        for b in 0..nb:
            var cur: U64 = U64(0)
            for i in 64 * b..min(64 * b + 64, n):
                while cur != U64(0) and before(
                    q.values[keys.nth(i)],
                    q.values[keys.nth(64 * b + bit_width(cur) - 1)],
                ):
                    cur ^= U64(1) << (bit_width(cur) - 1)
                cur |= U64(1) << (i - 64 * b)
                q.mask[i] = cur
        for b in 0..nb: q.top.push(q.in_block(64 * b, min(64 * b + 64, n) - 1))
        var k = 1
        while (1 << k) <= nb:
            for b in 0..nb:
                q.top.push(
                    if b + (1 << k) <= nb: q.better(
                        q.top[(k - 1) * nb + b],
                        q.top[(k - 1) * nb + b + (1 << (k - 1))],
                    )
                    else: q.top[(k - 1) * nb + b]
                )
            k += 1
        q

    /// The position of the best element of the non-empty range `r` under `before`; the leftmost
    /// when several are equally best (neither is `before` the other).
    ///
    /// cost: \(O(1)\)
    /// empty: `LinearRmq([3, 1]).argbest(1..1) == 0` (traps R0401)
    /// ties: `LinearRmq([2, 1, 4, 1]).argbest(0..4) == 1`
    /// traps: when `r` is empty or reaches outside `D`
    /// example: `LinearRmq([3, 1, 1, 4]).argbest(0..4) == 1`
    /// example: `LinearRmq([3, 1, 4], before: (x, y) => x > y).argbest(0..3) == 2`
    pub fn argbest(self, r: Range<D>) -> D:
        let (lo, hi) = r.ends
        assert lo < hi, "`argbest` needs a non-empty range"
        let h = hi - 1
        let (bl, bh) = (lo / 64, h / 64)
        if bl == bh: return keys.nth(self.in_block(lo, h))
        var ans = self.in_block(lo, 64 * bl + 63)
        if bl + 1 < bh:
            let k = bit_width(bh - bl - 1) - 1
            ans = self.better(ans, self.better(top[k * nb + bl + 1], top[k * nb + bh - (1 << k)]))
        keys.nth(self.better(ans, self.in_block(64 * bh, h)))

    /// The value of the best element of the non-empty range `r` under `before`; `a[argbest(r)]`.
    ///
    /// Use `try_best` when `r` may be empty.
    ///
    /// Equal-best values are interchangeable under `before`; `best` returns the one at the leftmost.
    ///
    /// cost: \(O(1)\)
    /// empty: `LinearRmq([3, 1]).best(1..1) == 0` (traps R0401)
    /// ties: `LinearRmq([(2, 'a'), (1, 'b'), (1, 'c')], before: (x, y) => x.0 < y.0).best(0..3) == (1, 'b')`
    /// traps: when `r` is empty or reaches outside `D`
    /// example: `LinearRmq([3, 1, 4], before: (x, y) => x > y).best(0..3) == 4`
    pub fn best(self, r: Range<D>) -> lends T:
        values[self.argbest(r)]

    /// The value of the best element of `r` like `best`, or `None` when `r` is empty.
    ///
    /// cost: \(O(1)\)
    /// empty: `LinearRmq([3, 1]).try_best(1..1) == None`
    /// ties: `LinearRmq([(2, 'a'), (1, 'b'), (1, 'c')], before: (x, y) => x.0 < y.0).try_best(0..3) == Some((1, 'b'))`
    /// traps: when a non-empty `r` reaches outside `D`
    /// example: `LinearRmq([3, 1]).try_best(1..1) == None`
    /// example: `LinearRmq([3, 1]).try_best(0..2) == Some(1)`
    pub fn try_best(self, r: Range<D>) -> lends ?T:
        let (lo, hi) = r.ends
        if lo >= hi: None else: Some(self.best(r))

@test
fn linear_rmq_keeps_its_values_over_any_domain():
    domain V = 5..=200
    let a = [V] v => rand(-9, 9)
    let q = LinearRmq(a.clone())
    for v in V:
        assert q.values[v] == a[v]
    for _ in 0..200:
        let (x, y) = (rand(5, 200), rand(5, 200))
        let r = V(min(x, y))..=V(max(x, y))
        assert q.best(r) == [a[v] for v in r].min()!
        assert q.values[q.argbest(r)] == q.best(r)

@test
fn range_min_matches_brute_force():
    domain V = 1..=13
    let a = [V] v => rand(-50, 50)
    let st = SparseTable<V, Int>(min, a)
    for l in V:
        for r in l..=V.last!:
            assert st.fold(l..=r) == [a[v] for v in l..=r].min()!
    assert st.fold(..=V(5)) == [a[v] for v in V if v <= V(5)].min()!
    assert st.fold(V(8)..) == [a[v] for v in V if v >= V(8)].min()!

@test
fn gcd_max_bitwise_and_custom_semigroup_tables():
    domain V = 0..6
    let a = [V] v => [12, 18, 6, 30, 7, 9][v.ord]
    assert SparseTable<V, Int>(gcd, a).fold(V(0)..=V(3)) == 6
    assert SparseTable<V, Int>(max, a).fold(V(2)..=V(5)) == 30
    assert SparseTable<V, Int>(&, a).fold(V(0)..=V(3)) == (12 & 18 & 6 & 30)
    assert SparseTable<V, Int>(|, a).fold(V(4)..=V(5)) == (7 | 9)
    // An idempotent semigroup with no identity at all: pick the entry with smaller key, tie-breaking by value
    let pairs = [V] v => (a[v], v.ord)
    let pick = SparseTable<V, (Int, Int)>((x, y) => if x < y: x else: y, pairs)
    assert pick.fold(V(0)..=V(3)) == (6, 2)
    assert pick.fold(V(3)..=V(3)) == (30, 3)

@test
fn idempotence_separates_min_from_sum():
    assert idempotent<Int>(min, [-2, 0, 7])
    assert idempotent<Int>(&, [-2, 0, 7])
    assert not idempotent<Int>(+, [-2, 0, 7])

@test
fn disjoint_sparse_table_handles_non_idempotent_non_commutative_folds():
    domain V = 1..=13
    let a = [V] _ => rand(-20, 20)
    let st_sum = DisjointSparseTable<V, Int>(+, a)
    for l in V:
        for r in l..=V.last!:
            assert st_sum.fold(l..=r) == sum(a[v] for v in l..=r)
    domain P = 0..7
    let names = ["a", "b", "c", "d", "e", "f", "g"]
    let words = [P] p => names[p.ord]
    let st_cat = DisjointSparseTable<P, Str>((x, y) => x + y, words)
    assert st_cat.fold(P(0)..=P(6)) == "abcdefg"
    assert st_cat.fold(P(2)..=P(4)) == "cde"
    assert st_cat.fold(P(5)..=P(5)) == "f"

impl Show for SparseTable<D: Domain, T: Show>:
    /// The values it was built from, in key order, space-separated.
    ///
    /// example: `"{SparseTable(min, [3, 1, 2])}" == "3 1 2"`
    fn show(t):
        var out = ""
        for i in D:
            if not out.is_empty: out += " "
            out += "{t.get(i)}"
        out

impl Show for DisjointSparseTable<D: Domain, T: Show>:
    /// The values it was built from, in key order, space-separated.
    ///
    /// example: `"{DisjointSparseTable((x, y) => x + y, [3, 1, 2])}" == "3 1 2"`
    fn show(t):
        var out = ""
        for i in D:
            if not out.is_empty: out += " "
            out += "{t.get(i)}"
        out

impl Show for SparseTable2D<R: Domain, C: Domain, T: Show>:
    /// The grid it was built from, one row of values per line.
    ///
    /// example: `domain R = 0..2; domain C = 0..2; "{SparseTable2D(min, [R, C] (r, c) => r.ord * 2 + c.ord)}" == "0 1\n2 3"`
    fn show(t):
        var out = ""
        for r in R:
            if not out.is_empty: out += "\n"
            var row = ""
            for c in C:
                if not row.is_empty: row += " "
                row += "{t.get(r, c)}"
            out += row
        out

impl Show for LinearRmq<D, T: Show>:
    /// The values it was built from, in key order, space-separated.
    ///
    /// example: `"{LinearRmq([3, 1, 2])}" == "3 1 2"`
    fn show(t):
        var out = ""
        for x in t.values:
            if not out.is_empty: out += " "
            out += "{x}"
        out
