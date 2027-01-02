//! Disjoint sets over a domain, with optional values per set, parities, and rollback.
//!
//! start: `Dsu`, `ParityDsu`, `PotentialDsu`, `PersistentDsu`
//! example: `var d = Dsu<0..4>(); d.unite(0, 1); d.unite(2, 3); d.components == 2`
use std.algebra.{Group, GroupOp}
use std.marks.{Id}
use std.persistent.{PArena}
use std.show.{Fmt, Inspect}

/// A point in the history of a structure that can step back in time, returned by `mark()`
/// and taken by `undo_to`. Its own type, so it can't be mixed up with a count or an index.
///
/// example: `var d = Dsu<0..2>(); let m: Mark = d.mark(); d.unite(0, 1); d.undo_to(m); not d.same(0, 1)`
pub struct Mark(at: 0..=2_000_000_000)

/// Union-find with path halving and union by size.
/// `root`, `unite`, `same` and `size` are \(O(\alpha(n))\) amortized; memory is one `[V]` array (4 B/vertex).
///
/// It can also step back in time: `let snap = d.mark()` remembers the present and
/// `d.undo_to(snap)` returns to it. From the first
/// `mark` on, paths are no longer shortened (a shortened path cannot be restored), so every
/// operation is \(O(\log n)\) and each `unite` costs one entry of memory until it is undone.
///
/// example: `var d = Dsu<0..4>(); d.unite(0, 1); d.unite(2, 3); d.components == 2`
pub struct Dsu<V: Domain>:
    @cache p: List<-2_147_483_648..=2_147_483_647>
    pub var parts: Int
    /// Pairs `[child_ord, old_neg_size]` pushed flat since the first `mark`.
    pub joined: List<-2_147_483_648..=2_147_483_647>
    var marked: Bool

    /// A union-find over `V` with every position in its own set. Pass `rollback: true` to switch
    /// path shortening off from the start, as the first `mark()` would.
    ///
    /// cost: \(O(n)\) for n = `V.count`; one `[V]` array
    /// traps: never
    /// example: `let d = Dsu<0..3>(); d.components == 3`
    pub fn new(rollback: Bool = false) -> Dsu<V> = Dsu(
        List.filled(V.count, -1),
        V.count,
        [],
        rollback,
    )

    fn find_ord(self, start: Int) -> Int:
        var x = start
        unchecked:
            if marked:
                while p[x] >= 0: x = p[x]
            else:
                while p[x] >= 0:
                    let par = p[x]
                    if p[par] >= 0: p[x] = p[par]
                    x = par
        x

    /// The representative of `v`'s set: the root that union by size kept. Two positions are in one
    /// set exactly when they have the same representative.
    ///
    /// Halves the path it walks through `@cache`, so a read-only `Dsu` answers it too; from the
    /// first `mark` on, paths are left alone.
    ///
    /// The representative is fixed by the merges: the larger set's root, `a`'s root on equal sizes.
    ///
    /// cost: \(O(\alpha(n))\) amortized; \(O(\log n)\) after the first `mark`
    /// ties: `var d = Dsu<0..3>(); d.unite(1, 2); d.unite(0, 1); d.root(2) == 1 and d.root(0) == 1`
    /// traps: never
    /// example: `var d = Dsu<0..4>(); d.unite(2, 3); d.root(3) == 2 and d.root(0) == 0`
    @lint(
        hand_rolled_dsu,
        from: "par[u] = root(par[u])\nreturn par[u]",
        to: "par.root",
        holes: "par, u, root",
    )
    @lint(
        hand_rolled_dsu,
        from: "par[u] = root(par[u])\npar[u]",
        to: "par.root",
        holes: "par, u, root",
    )
    @lint(
        hand_rolled_dsu,
        from: "fn root(u: V) -> V:\n    var r = u\n    while let p = par[r]: r = p\n    var x = u\n    while let p = par[x]:\n        par[x] = r\n        x = p\n    r",
        to: "par.root",
        holes: "par",
    )
    @lint(
        hand_rolled_dsu,
        from: "fn root(u: Int) -> Int:\n    var r = u\n    while let p = par[r]: r = p\n    var x = u\n    while let p = par[x]:\n        par[x] = r\n        x = p\n    r",
        to: "par.root",
        holes: "par",
    )
    @lint(
        hand_rolled_dsu,
        from: "while par[x] != x:\n    par[x] = par[par[x]]\n    x = par[x]",
        to: "par.root(x)",
        holes: "par, x",
    )
    pub fn root(self, v: V) -> V = V.nth(self.find_ord(v.ord))

    /// The present, to return to with [`undo_to`](Dsu.undo_to). The first call switches path
    /// shortening off for good.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var d = Dsu<0..3>(); let m = d.mark(); d.unite(0, 1); d.undo_to(m); d.components == 3`
    pub fn mark(mut self) -> Mark:
        marked = true
        Mark(joined.len)

    /// Undoes every `unite` made since `snap = mark()`, newest first, so the sets, sizes and
    /// representatives are exactly what they were at the mark. Marks nest: undoing to an older mark
    /// passes over newer ones.
    ///
    /// cost: \(O(1)\) per undone `unite`
    /// traps: when `snap` lies after the present (its changes were already undone)
    /// example: `var d = Dsu<0..3>(); d.unite(0, 1); let m = d.mark(); d.unite(1, 2); d.undo_to(m); d.same(0, 1) and not d.same(0, 2)`
    pub fn undo_to(mut self, snap: Mark):
        assert snap.at <= joined.len
        var i = joined.len
        unchecked:
            while i > snap.at:
                i -= 2
                let y = joined[i]
                let neg_sy = joined[i + 1]
                let r = p[y]
                p[r] -= neg_sy
                p[y] = neg_sy
                parts += 1
        joined.truncate(snap.at)

    /// Merges the sets of `a` and `b`; `false` if they were already one set (nothing changes then).
    ///
    /// The root of the larger set is kept; on equal sizes `a`'s root is kept.
    ///
    /// cost: \(O(\alpha(n))\) amortized; \(O(\log n)\) after the first `mark`, plus one log entry
    /// traps: never
    /// example: `var d = Dsu<0..3>(); d.unite(0, 1) and not d.unite(1, 0)`
    pub fn unite(mut self, a: V, b: V) -> Bool = self.merge(a, b) != None

    /// As [`unite`](Dsu.unite), but says which root stayed and which went under it, so data kept
    /// per set can follow: `if let (kept, merged) = d.merge(a, b): sum[kept] += sum[merged]`.
    /// `None` if `a` and `b` were already one set.
    ///
    /// cost: as `unite`
    /// traps: never
    /// example: `var d = Dsu<0..3>(); d.merge(1, 0) == Some((kept: 1, merged: 0))`
    /// example: `var d = Dsu<0..3>(); d.unite(0, 1); d.merge(2, 1) == Some((kept: 0, merged: 2))`
    /// example: `var d = Dsu<0..3>(); d.unite(0, 1); d.merge(1, 0) == None`
    pub fn merge(mut self, a: V, b: V) -> ?(kept: V, merged: V):
        var x = self.find_ord(a.ord)
        var y = self.find_ord(b.ord)
        if x == y: return None
        unchecked:
            if p[x] > p[y]: swap(mut x, mut y)
            let neg_sy = p[y]
            p[x] += neg_sy
            p[y] = x
            parts -= 1
            if marked:
                joined.push(y)
                joined.push(neg_sy)
        Some((kept: V.nth(x), merged: V.nth(y)))

    /// Whether `a` and `b` are in the same set.
    ///
    /// cost: \(O(\alpha(n))\) amortized; \(O(\log n)\) after the first `mark`
    /// traps: never
    /// example: `var d = Dsu<0..3>(); d.unite(0, 2); d.same(2, 0) and not d.same(0, 1)`
    pub fn same(self, a: V, b: V) -> Bool = self.find_ord(a.ord) == self.find_ord(b.ord)

    /// The number of positions in `v`'s set, `v` included.
    ///
    /// cost: \(O(\alpha(n))\) amortized; \(O(\log n)\) after the first `mark`
    /// traps: never
    /// example: `var d = Dsu<0..3>(); d.unite(0, 2); d.size(2) == 2 and d.size(1) == 1`
    pub fn size(self, v: V) -> Int:
        let r = self.find_ord(v.ord)
        unchecked:
            return -p[r]

    /// The number of sets: `V.count` minus the successful `unite`s still in effect.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var d = Dsu<0..4>(); d.unite(0, 1); d.unite(1, 0); d.components == 3`
    @get pub fn components(self) -> Int = parts

    /// The representative of each set, once each, lazily.
    ///
    /// cost: \(O(n)\) for the whole walk, no allocation
    /// empty: `Dsu<0..0>().roots().count() == 0`
    /// order: increasing positions of `V`
    /// traps: never
    /// example: `var d = Dsu<0..4>(); d.unite(3, 1); d.roots().collect() == [0, 2, 3]`
    pub fn roots(self) -> yields V:
        for v in V:
            unchecked:
                if p[v.ord] < 0: yield v

    /// Every set as a list of its positions, each position in exactly one list.
    ///
    /// cost: \(O(n \alpha(n))\); allocates the lists
    /// empty: `Dsu<0..0>().groups() == []`
    /// order: lists by their least position, positions increasing within each
    /// traps: never
    /// example: `var d = Dsu<0..4>(); d.unite(3, 1); d.groups() == [[0], [1, 3], [2]]`
    pub fn groups(self) -> List<List<V>>:
        var gid: [V]Int = -1
        var out: List<List<V>> = []
        for v in V:
            let r = self.root(v)
            if gid[r] < 0:
                gid[r] = out.len
                out.push([])
            out[gid[r]].push(v)
        out

/// Union-find where every set carries a value of type `T`. When two sets merge, the
/// merged set gets `join(value of a's set, value of b's set)` for `unite(a, b)`, whichever
/// root is kept, so a directional join like `(_, b) => b` means "b's value wins".
/// Costs are those of `Dsu`, plus one `join` per merge; memory is `Dsu`'s one `[V]` array
/// plus the values.
///
/// `mark` and `undo_to` step back in time like `Dsu`'s, and restore the values too: every
/// merge and every `set` since the mark is undone, \(O(1)\) each.
///
/// example: `var d = DsuOf<0..3, Int>(init: i => i + 1, join: (x, y) => x + y); d.unite(0, 2); d.get(0) == 4`
pub struct DsuOf<V, T>:
    /// As `Dsu.p`: a root holds minus its set's size, any other position its parent.
    @cache p: List<-2_147_483_648..=2_147_483_647>
    val: [V]T
    join: (T, T) -> T
    var parts: Int
    /// Since the first `mark`, one entry per change: the root that went under another (the
    /// root itself for a `set`), the root whose value changed, and that value before.
    pub log: List<(V, V, T)>
    /// The old `p` of each root that went under another, one per merge in `log`.
    gone: List<-2_147_483_648..=2_147_483_647>
    var marked: Bool

    /// A union-find over `V` with every position alone, the set of `v` holding `init(v)`, and
    /// `join` combining the values of two sets when they merge.
    ///
    /// cost: \(O(n)\) calls of `init`; two `[V]` arrays
    /// traps: never
    /// example: `let d = DsuOf<0..3, Int>(init: v => v + 1, join: (x, y) => x + y); d.get(2) == 3`
    pub fn new(init: (V) -> T, var join: (T, T) -> T) -> DsuOf<V, T> =
        DsuOf(List.filled(V.count, -1), [V] v => init(v), join, V.count, [], [], false)

    fn find_root(self, v: V) -> V:
        var x = v.ord
        unchecked:
            if marked:
                while p[x] >= 0: x = p[x]
            else:
                while p[x] >= 0:
                    let par = p[x]
                    if p[par] >= 0: p[x] = p[par]
                    x = par
            return V.nth(x)

    /// The representative of `v`'s set, as for [`Dsu.root`](Dsu.root). Halves paths through
    /// `@cache` until the first `mark`.
    ///
    /// The representative is fixed by the merges: the larger set's root, `a`'s root on equal sizes.
    ///
    /// cost: \(O(\alpha(n))\) amortized; \(O(\log n)\) after the first `mark`
    /// ties: `var d = DsuOf<0..3, Int>(init: v => Int(v), join: (x, y) => x + y); d.unite(1, 2); d.unite(0, 1); d.root(2) == 1 and d.root(0) == 1`
    /// traps: never
    /// example: `var d = DsuOf<0..3, Int>(init: v => Int(v), join: (x, y) => x + y); d.unite(1, 2); d.root(2) == 1`
    pub fn root(self, v: V) -> V = self.find_root(v)

    /// The value of `v`'s set.
    ///
    /// cost: \(O(\alpha(n))\) amortized; \(O(\log n)\) after the first `mark`
    /// traps: never
    /// example: `var d = DsuOf<0..3, Int>(init: v => v + 1, join: (x, y) => x + y); d.unite(0, 2); d.get(2) == 4 and d.get(1) == 2`
    pub fn get(self, v: V) -> lends T:
        let r = self.find_root(v)
        val[r]

    /// Replaces the value of `v`'s whole set with `x`.
    ///
    /// cost: \(O(\alpha(n))\) amortized; \(O(\log n)\) after the first `mark`, plus one log entry
    /// traps: never
    /// example: `var d = DsuOf<0..3, Int>(init: v => Int(v), join: (x, y) => x + y); d.unite(0, 1); d.set(1, 7); d.get(0) == 7`
    pub fn set(mut self, v: V, var x: T):
        let r = self.find_root(v)
        swap(mut x, mut val[r])
        if marked: log.push((r, r, x))

    /// Merges the sets of `a` and `b`, giving the merged set `join(value of a's set, value of b's
    /// set)` in that argument order whichever root is kept; `false` if they were already one set
    /// (the value is left alone then and `join` is not called).
    ///
    /// The root of the larger set is kept; on equal sizes `a`'s root is kept.
    ///
    /// cost: as [`Dsu.unite`](Dsu.unite), plus one call of `join`
    /// traps: never
    /// example: `var d = DsuOf<0..3, Int>(init: v => Int(v), join: (_, y) => y); d.unite(2, 0); d.get(2) == 0`
    /// example: `var d = DsuOf<0..3, Int>(init: v => Int(v), join: (x, y) => x + y); d.unite(0, 1); not d.unite(1, 0) and d.get(0) == 1`
    pub fn unite(mut self, a: V, b: V) -> Bool = self.merge(a, b) != None

    /// As [`unite`](DsuOf.unite), but says which root stayed and which went under it. `None` if
    /// `a` and `b` were already one set.
    ///
    /// cost: as `unite`
    /// traps: never
    /// example: `var d = DsuOf<0..3, Int>(init: v => Int(v), join: (x, y) => x + y); d.merge(2, 1) == Some((kept: 2, merged: 1))`
    pub fn merge(mut self, a: V, b: V) -> ?(kept: V, merged: V):
        let ra = self.find_root(a)
        let rb = self.find_root(b)
        if ra == rb: return None
        let joined = join(val[ra], val[rb])
        var (x, y) = (ra, rb)
        unchecked:
            if p[x.ord] > p[y.ord]: swap(mut x, mut y)
            let neg_sy = p[y.ord]
            p[x.ord] += neg_sy
            p[y.ord] = x.ord
            parts -= 1
            if marked: gone.push(neg_sy)
        var old = joined
        swap(mut old, mut val[x])
        if marked: log.push((y, x, old))
        Some((kept: x, merged: y))

    /// Whether `a` and `b` are in the same set.
    ///
    /// cost: \(O(\alpha(n))\) amortized; \(O(\log n)\) after the first `mark`
    /// traps: never
    /// example: `var d = DsuOf<0..3, Int>(init: v => Int(v), join: (x, y) => x + y); d.unite(0, 2); d.same(0, 2) and not d.same(1, 2)`
    pub fn same(self, a: V, b: V) -> Bool = self.find_root(a) == self.find_root(b)

    /// The number of positions in `v`'s set, `v` included.
    ///
    /// cost: \(O(\alpha(n))\) amortized; \(O(\log n)\) after the first `mark`
    /// traps: never
    /// example: `var d = DsuOf<0..3, Int>(init: v => Int(v), join: (x, y) => x + y); d.unite(0, 2); d.size(0) == 2`
    pub fn size(mut self, v: V) -> Int:
        let r = self.find_root(v)
        unchecked:
            return -p[r.ord]

    /// The number of sets.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var d = DsuOf<0..3, Int>(init: v => Int(v), join: (x, y) => x + y); d.unite(0, 2); d.components == 2`
    @get pub fn components(self) -> Int = parts

    /// The representative of each set, once each, lazily.
    ///
    /// cost: \(O(n)\) for the whole walk, no allocation
    /// empty: `DsuOf<0..0, Int>(init: v => Int(v), join: (x, y) => x + y).roots().count() == 0`
    /// order: increasing positions of `V`
    /// traps: never
    /// example: `var d = DsuOf<0..3, Int>(init: v => Int(v), join: (x, y) => x + y); d.unite(2, 0); d.roots().collect() == [1, 2]`
    pub fn roots(self) -> yields V:
        for v in V:
            unchecked:
                if p[v.ord] < 0: yield v

    /// The value of each set, once each, lazily: one per root, in the order of
    /// [`roots`](DsuOf.roots). \(O(1)\) to make.
    ///
    /// cost: \(O(n)\) for the whole walk, no allocation
    /// empty: `DsuOf<0..0, Int>(init: v => Int(v), join: (x, y) => x + y).values.count() == 0`
    /// order: by representative, increasing positions of `V`
    /// traps: never
    /// example: `var d = DsuOf<0..3, Int>(init: v => v + 1, join: (x, y) => x + y); d.unite(2, 0); d.values.collect() == [2, 4]`
    @get pub fn values(self) -> yields lends T:
        for v in V:
            unchecked:
                if p[v.ord] < 0: yield val[v]

    /// The present, to return to with [`undo_to`](DsuOf.undo_to). The first call switches path
    /// shortening off for good.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var d = DsuOf<0..2, Int>(init: v => Int(v), join: (x, y) => x + y); let m = d.mark(); d.unite(0, 1); d.undo_to(m); d.get(0) == 0`
    pub fn mark(mut self) -> Mark:
        marked = true
        Mark(log.len)

    /// Undoes every merge and every `set` made since `snap = mark()`, newest first, restoring the
    /// sets and their values exactly.
    ///
    /// cost: \(O(1)\) per undone change
    /// traps: when `snap` lies after the present (its changes were already undone)
    /// example: `var d = DsuOf<0..2, Int>(init: v => Int(v), join: (x, y) => x + y); let m = d.mark(); d.unite(0, 1); d.set(0, 9); d.undo_to(m); d.get(0) == 0 and d.get(1) == 1`
    pub fn undo_to(mut self, snap: Mark):
        assert snap.at <= log.len
        while log.len > snap.at:
            let (y, x, old) = log.pop()!
            if y != x:
                let neg_sy = gone.pop()!
                unchecked:
                    p[x.ord] -= neg_sy
                    p[y.ord] = neg_sy
                parts += 1
            val[x] = old

    /// Every set as a list of its positions, as `Dsu.groups`; values are read with `get`.
    ///
    /// cost: \(O(n \alpha(n))\); allocates the lists
    /// empty: `var d = DsuOf<0..0, Int>(init: v => Int(v), join: (x, y) => x + y); d.groups() == []`
    /// order: lists by their least position, positions increasing within each
    /// traps: never
    /// example: `var d = DsuOf<0..3, Int>(init: v => Int(v), join: (x, y) => x + y); d.unite(2, 0); d.groups() == [[0, 2], [1]]`
    pub fn groups(mut self) -> List<List<V>>:
        var gid: [V]Int = -1
        var out: List<List<V>> = []
        for v in V:
            let r = self.root(v)
            if gid[r] < 0:
                gid[r] = out.len
                out.push([])
            out[gid[r]].push(v)
        out

/// Union-find that knows, for two positions of one set, whether they are on the same side
/// or on opposite sides: two-colouring, parity constraints, `x[a] xor x[b] == d`.
/// `unite` and `diff` are \(O(\log n)\) (union by size; paths are never shortened, so `mark` and
/// `undo_to` work at any time, \(O(1)\) per undone `unite`). Memory is three `[V]` arrays.
///
/// example: `var d = ParityDsu<0..3>(); d.unite(0, 1); d.unite(1, 2); d.diff(0, 2) == Some(false)`
pub struct ParityDsu<V>:
    up: [V]V
    sz: [V]1..=V.count
    /// Is the position on the other side from `up` of it?
    pub flip: [V]Bool
    /// One entry per `unite` that changed something: the root it hung under another root,
    /// or (with `false`) the root of a set where it found a contradiction.
    pub log: List<(V, Bool)>
    var conflicts: 0..=2_000_000_000
    var parts: 0..=2_000_000_000

    /// A parity union-find over `V` with every position alone and nothing known.
    ///
    /// cost: \(O(n)\); three `[V]` arrays
    /// traps: never
    /// example: `let d = ParityDsu<0..3>(); d.consistent and d.diff(0, 1) == None`
    pub fn new() -> ParityDsu<V>:
        ParityDsu([V] v => v, [V] v => 1, [V] v => false, [], 0, V.count)

    /// The representative of `v`'s set and whether `v` is on the other side from it.
    ///
    /// The representative is fixed by the merges: the larger set's root, `a`'s root on equal sizes.
    ///
    /// cost: \(O(\log n)\)
    /// ties: `var d = ParityDsu<0..3>(); d.unite(1, 2); d.unite(0, 1); d.root(2).root == 1 and d.root(0).root == 1`
    /// traps: never
    /// example: `var d = ParityDsu<0..3>(); d.unite(0, 1); d.root(1) == (root: 0, flip: true)`
    /// example: `let d = ParityDsu<0..3>(); d.root(2) == (root: 2, flip: false)`
    pub fn root(self, v: V) -> (root: V, flip: Bool):
        var (x, side) = (v, false)
        while up[x] != x:
            side = side != flip[x]
            x = up[x]
        (root: x, flip: side)

    /// Records that `a` and `b` are on opposite sides (`differ: false`: the same side). An edge of
    /// a graph is `unite(u, v)`.
    ///
    /// Returns `false` when that contradicts what is already known: nothing is merged, the
    /// contradiction is counted, and [`consistent`](ParityDsu.consistent) stays false until it is
    /// undone. A constraint that is already implied returns `true` and changes nothing. Merging keeps
    /// the larger set's root, `a`'s root on equal sizes.
    ///
    /// cost: \(O(\log n)\), plus one log entry when it merges or contradicts
    /// traps: never
    /// example: `var d = ParityDsu<0..3>(); d.unite(0, 1); d.unite(1, 2); not d.unite(0, 2) and not d.consistent`
    /// example: `var d = ParityDsu<0..3>(); d.unite(0, 1); d.unite(1, 2); d.unite(0, 2, differ: false) and d.consistent`
    pub fn unite(mut self, a: V, b: V, differ: Bool = true) -> Bool:
        let (ra, sa) = self.root(a)
        let (rb, sb) = self.root(b)
        if ra == rb:
            if (sa != sb) == differ: return true
            conflicts += 1
            log.push((ra, false))
            return false
        let (big, small) = if sz[ra] >= sz[rb]: (ra, rb) else: (rb, ra)
        up[small] = big
        flip[small] = (sa != sb) != differ
        sz[big] += sz[small]
        parts -= 1
        log.push((small, true))
        true

    /// Whether `a` and `b` are on opposite sides; `None` when nothing relates them yet.
    ///
    /// cost: \(O(\log n)\)
    /// traps: never
    /// example: `var d = ParityDsu<0..3>(); d.unite(0, 1); d.unite(1, 2); d.diff(0, 2) == Some(false) and d.diff(1, 0) == Some(true)`
    /// example: `ParityDsu<0..3>().diff(0, 2) == None`
    pub fn diff(self, a: V, b: V) -> ?Bool:
        let (ra, sa) = self.root(a)
        let (rb, sb) = self.root(b)
        if ra != rb: None else: sa != sb

    /// Whether `a` and `b` are in the same set, so that their relative side is known.
    ///
    /// cost: \(O(\log n)\)
    /// traps: never
    /// example: `var d = ParityDsu<0..3>(); d.unite(0, 1); d.same(1, 0) and not d.same(0, 2)`
    pub fn same(self, a: V, b: V) -> Bool = self.root(a).root == self.root(b).root

    /// The number of positions in `v`'s set, `v` included.
    ///
    /// cost: \(O(\log n)\)
    /// traps: never
    /// example: `var d = ParityDsu<0..3>(); d.unite(0, 1); d.unite(1, 2); d.size(2) == 3`
    pub fn size(self, v: V) -> Int = sz[self.root(v).root]

    /// The number of sets: `V.count` minus the merging `unite`s still in effect.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var d = ParityDsu<0..4>(); d.unite(0, 1); d.unite(1, 0, differ: false); d.components == 3`
    @get pub fn components(self) -> Int = parts

    /// Every set as a list of its positions, each position in exactly one list.
    ///
    /// cost: \(O(n \log n)\); allocates the lists
    /// empty: `ParityDsu<0..0>().groups() == []`
    /// order: lists by their least position, positions increasing within each
    /// traps: never
    /// example: `var d = ParityDsu<0..4>(); d.unite(3, 1); d.groups() == [[0], [1, 3], [2]]`
    pub fn groups(self) -> List<List<V>>:
        var gid: [V]Int = -1
        var out: List<List<V>> = []
        for v in V:
            let r = self.root(v).root
            if gid[r] < 0:
                gid[r] = out.len
                out.push([])
            out[gid[r]].push(v)
        out

    /// Whether no contradiction is in effect: every `unite` since the last undone one agreed with
    /// those before it. For a graph: is it two-colourable?
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var d = ParityDsu<0..3>(); d.unite(0, 1); d.unite(1, 2); d.unite(2, 0); not d.consistent`
    @get pub fn consistent(self) -> Bool = conflicts == 0

    /// The present, to return to with [`undo_to`](ParityDsu.undo_to). Paths are never shortened,
    /// so marking changes nothing else.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var d = ParityDsu<0..2>(); let m = d.mark(); d.unite(0, 1); d.undo_to(m); d.diff(0, 1) == None`
    pub fn mark(self) -> Mark = Mark(log.len)

    /// Takes back every `unite` since `snap = mark()`, contradictions included, newest first.
    ///
    /// cost: \(O(1)\) per undone `unite`
    /// traps: when `snap` lies after the present (its changes were already undone)
    /// example: `var d = ParityDsu<0..3>(); d.unite(0, 1); d.unite(1, 2); let m = d.mark(); d.unite(2, 0); d.undo_to(m); d.consistent`
    pub fn undo_to(mut self, snap: Mark):
        assert snap.at <= log.len
        while log.len > snap.at:
            let (y, joined) = log.pop()!
            if not joined:
                conflicts -= 1
            else:
                sz[up[y]] -= sz[y]
                parts += 1
                up[y] = y
                flip[y] = false

/// Weighted (potential / difference-constraint) union-find over domain `V` with `Mark` rollback.
/// Maintains constraints of the form `val[b] - val[a] == diff`, where `-` is the inverse of a
/// commutative group on `W`: `+` on `Int` by default, `^` for xor potentials, or any `Group`.
/// All operations are \(O(\log n)\); `mark` and `consistent` are \(O(1)\); `undo_to` is \(O(1)\) per
/// undone step.
///
/// example: `var d = PotentialDsu<0..3>(); d.unite(0, 1, 7); d.unite(1, 2, -4); d.diff(0, 2) == Some(3)`
pub struct PotentialDsu<V, W = Int>:
    g: Group<W>
    up: [V]V
    sz: [V]1..=V.count
    pot: [V]W
    var parts: 0..=2_000_000_000
    var conflicts: 0..=2_000_000_000
    log: List<(V, Bool)>

    /// A potential union-find over `V` with every position alone at the identity potential.
    /// Constraints combine with the group `op` (`+`, `^`, or a `Group(id, op, inv)`), which
    /// must commute.
    ///
    /// cost: \(O(n)\); three `[V]` arrays
    /// traps: never
    /// example: `let d = PotentialDsu<0..3>(); d.components == 3 and d.consistent`
    /// example: `var d = PotentialDsu<0..3, Int>(op: ^); d.unite(0, 1, 6); d.unite(1, 2, 3); d.diff(0, 2) == Some(5)`
    pub fn new<G: GroupOp<W>>(op: G = (+)) -> PotentialDsu<V, W>:
        let g = Group<W>.of(op)
        PotentialDsu(g, [V] v => v, [V] _ => 1, [V] _ => g.id, V.count, 0, [])

    /// The representative of `v`'s set and `val[v] - val[root]`.
    ///
    /// The representative is fixed by the merges: the larger set's root, `a`'s root on equal sizes.
    ///
    /// cost: \(O(\log n)\)
    /// ties: `var d = PotentialDsu<0..3>(); d.unite(1, 2, 0); d.unite(0, 1, 0); d.root(2).root == 1 and d.root(0).root == 1`
    /// traps: never
    /// example: `var d = PotentialDsu<0..3>(); d.unite(0, 1, 5); d.root(1) == (root: 0, offset: 5)`
    /// example: `let d = PotentialDsu<0..3>(); d.root(2) == (root: 2, offset: 0)`
    pub fn root(self, v: V) -> lends(self) (root: V, offset: W):
        var x = v
        var d = g.id
        while up[x] != x:
            d = g.op(d, pot[x])
            x = up[x]
        (root: x, offset: d)

    /// Records `val[b] - val[a] == diff`.
    ///
    /// Returns `false` when that contradicts what is already known: nothing is merged, the
    /// contradiction is counted, and [`consistent`](PotentialDsu.consistent) stays false until it is
    /// undone. A constraint that is already implied returns `true` and changes nothing. Merging keeps
    /// the larger set's root, `a`'s root on equal sizes.
    ///
    /// cost: \(O(\log n)\), plus one log entry when it merges or contradicts
    /// traps: never
    /// example: `var d = PotentialDsu<0..3>(); d.unite(0, 1, 5); d.unite(1, 2, 3); not d.unite(0, 2, 7) and d.unite(0, 2, 8)`
    pub fn unite(mut self, a: V, b: V, diff: W) -> Bool where W: Eq:
        let (ra, da) = self.root(a)
        let (rb, db) = self.root(b)
        if ra == rb:
            if g.op(db, g.inv(da)) == diff: return true
            conflicts += 1
            log.push((ra, false))
            return false
        if sz[ra] >= sz[rb]:
            let off = g.op(g.op(da, diff), g.inv(db))
            up[rb] = ra
            pot[rb] = off
            sz[ra] += sz[rb]
            parts -= 1
            log.push((rb, true))
        else:
            let off = g.op(db, g.inv(g.op(diff, da)))
            up[ra] = rb
            pot[ra] = off
            sz[rb] += sz[ra]
            parts -= 1
            log.push((ra, true))
        true

    /// `val[b] - val[a]` when `a` and `b` are in the same set, else `None`.
    ///
    /// cost: \(O(\log n)\)
    /// traps: never
    /// example: `var d = PotentialDsu<0..3>(); d.unite(0, 1, 5); d.unite(1, 2, 3); d.diff(0, 2) == Some(8) and d.diff(2, 0) == Some(-8)`
    /// example: `PotentialDsu<0..3>().diff(0, 1) == None`
    pub fn diff(self, a: V, b: V) -> ?W:
        let (ra, da) = self.root(a)
        let (rb, db) = self.root(b)
        if ra != rb: None else: g.op(db, g.inv(da))

    /// Whether `a` and `b` are in the same set, so that their difference is known.
    ///
    /// cost: \(O(\log n)\)
    /// traps: never
    /// example: `var d = PotentialDsu<0..3>(); d.unite(2, 0, 1); d.same(0, 2) and not d.same(0, 1)`
    pub fn same(self, a: V, b: V) -> Bool = self.root(a).root == self.root(b).root

    /// The number of positions in `v`'s set, `v` included.
    ///
    /// cost: \(O(\log n)\)
    /// traps: never
    /// example: `var d = PotentialDsu<0..3>(); d.unite(2, 0, 1); d.size(0) == 2`
    pub fn size(self, v: V) -> Int = sz[self.root(v).root]

    /// The number of sets.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var d = PotentialDsu<0..3>(); d.unite(0, 1, 5); d.components == 2`
    @get pub fn components(self) -> Int = parts

    /// Whether no contradiction is in effect.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var d = PotentialDsu<0..2>(); d.unite(0, 1, 5); not d.unite(1, 0, 5) and not d.consistent`
    @get pub fn consistent(self) -> Bool = conflicts == 0

    /// The present, to return to with [`undo_to`](PotentialDsu.undo_to).
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var d = PotentialDsu<0..2>(); let m = d.mark(); d.unite(0, 1, 5); d.undo_to(m); d.diff(0, 1) == None`
    pub fn mark(self) -> Mark = Mark(log.len)

    /// Takes back every `unite` since `snap = mark()`, contradictions included, newest first.
    ///
    /// cost: \(O(1)\) per undone `unite`
    /// traps: when `snap` lies after the present (its changes were already undone)
    /// example: `var d = PotentialDsu<0..2>(); d.unite(0, 1, 5); let m = d.mark(); d.unite(1, 0, 5); d.undo_to(m); d.consistent and d.diff(0, 1) == Some(5)`
    pub fn undo_to(mut self, snap: Mark):
        assert snap.at <= log.len
        while log.len > snap.at:
            let (y, joined) = log.pop()!
            if not joined:
                conflicts -= 1
            else:
                sz[up[y]] -= sz[y]
                up[y] = y
                pot[y] = g.id
                parts += 1

impl Show for PotentialDsu<V: Show, W: Show>:
    /// Each position's `root:offset`, in `V` order; read-only.
    fn show(d):
        var out = ""
        for v in V:
            let (root, offset) = d.root(v)
            if not out.is_empty: out += " "
            out += "{root}:{offset}"
        out

/// Domain-indexed array `[D]T` with `Mark` rollback.
/// `get`, `set`, and `mark` are \(O(1)\); `undo_to` is \(O(1)\) per undone write.
///
/// example: `var a = RollbackArray<0..3, Int>(init: i => Int(i)); let m = a.mark(); a.set(2, 8); a.undo_to(m); a.get(2) == 2`
pub struct RollbackArray<D, T>:
    data: [D]T
    log: List<(D, T)>

    /// An array over `D` holding `init(i)` at each `i`, that can step back to any mark.
    ///
    /// cost: \(O(n)\) calls of `init`, for n = `D.count`
    /// traps: never
    /// example: `let a = RollbackArray<0..3, Int>(init: i => Int(i) * Int(i)); a.get(2) == 4`
    pub fn new(init: D -> T) -> RollbackArray<D, T> = RollbackArray([D] i => init(i), [])

    /// The current value at `i`.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var a = RollbackArray<0..3, Int>(init: i => Int(i)); a.set(1, 7); a.get(1) == 7 and a.get(2) == 2`
    pub fn get(self, i: D) -> lends T = data[i]

    /// Sets `i` to `val`, logging the previous value so `undo_to` can restore it. Every `set` is
    /// logged, marked or not.
    ///
    /// cost: \(O(1)\), plus one log entry
    /// traps: never
    /// example: `var a = RollbackArray<0..2, Int>(init: _ => 0); a.set(0, 5); a.get(0) == 5`
    pub fn set(mut self, i: D, var val: T):
        swap(mut val, mut data[i])
        log.push((i, val))

    /// The present, to return to with [`undo_to`](RollbackArray.undo_to).
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var a = RollbackArray<0..2, Int>(init: _ => 0); let m = a.mark(); a.set(1, 3); a.undo_to(m); a.get(1) == 0`
    pub fn mark(self) -> Mark = Mark(log.len)

    /// Reverts every `set` since `snap = mark()`, newest first, so each position holds what it held
    /// at the mark.
    ///
    /// cost: \(O(1)\) per undone `set`
    /// traps: when `snap` lies after the present (its changes were already undone)
    /// example: `var a = RollbackArray<0..2, Int>(init: _ => 0); let m = a.mark(); a.set(0, 5); a.set(0, 6); a.undo_to(m); a.get(0) == 0`
    pub fn undo_to(mut self, snap: Mark):
        assert snap.at <= log.len
        while log.len > snap.at:
            let (i, old) = log.pop()!
            data[i] = old

/// One node of a `PersistentDsu<V>`'s path-copied array: a leaf holds one position's parent and,
/// at a root, its set's size; an inner node holds its two halves. Nodes live in a
/// `PArena<DsuNode<V>>` the caller holds.
///
/// example: `use std.persistent.{PArena}; domain V = 0..4; var ar = PArena<DsuNode<V>>(); let d = PersistentDsu<V>.new(mut ar); ar.len == 7 and d.size(ar, 0) == 1`
pub struct DsuNode<V>:
    _l: ?Id<DsuNode<V>> = None
    _r: ?Id<DsuNode<V>> = None
    _parent: Int = 0
    _size: Int = 0

/// One version of a persistent disjoint-set union over domain `V`: an immutable value whose nodes
/// live in a `PArena<DsuNode<V>>` the caller holds and passes to every call. `unite` returns a new
/// version and leaves `self` readable; versions share every node they did not change.
///
/// Union by size without path compression keeps every tree \(O(\log n)\) deep, and each parent
/// lookup walks one \(O(\log n)\) path of the array, so queries take \(O(\log^2 n)\). A version only
/// reads nodes of the arena that built it.
///
/// example: `use std.persistent.{PArena}; domain V = 0..4; var ar = PArena<DsuNode<V>>(); let d = PersistentDsu<V>.new(mut ar); let e = d.unite(mut ar, 1, 3); e.same(ar, 1, 3) and not d.same(ar, 1, 3)`
pub struct PersistentDsu<V: Domain>:
    _root: Id<DsuNode<V>>

    /// The version where every position of `V` is alone, built in `ar`.
    ///
    /// cost: \(O(n)\) time and \(2n - 1\) arena nodes
    /// traps: never
    /// example: `use std.persistent.{PArena}; domain V = 0..3; var ar = PArena<DsuNode<V>>(); let d = PersistentDsu<V>.new(mut ar); not d.same(ar, 0, 1) and ar.len == 5`
    pub fn new(mut ar: PArena<DsuNode<V>>) -> PersistentDsu<V> =
        PersistentDsu(build(mut ar, 0, V.count))

    /// The representative of `v`'s set, chosen by union by size as in [`Dsu.root`](Dsu.root).
    ///
    /// cost: \(O(\log^2 n)\)
    /// ties: `use std.persistent.{PArena}; domain V = 0..2; var ar = PArena<DsuNode<V>>(); let d = PersistentDsu<V>.new(mut ar); d.unite(mut ar, 0, 1).root(ar, 1) == 0`
    /// traps: never
    /// example: `use std.persistent.{PArena}; domain V = 0..3; var ar = PArena<DsuNode<V>>(); let d = PersistentDsu<V>.new(mut ar); let e = d.unite(mut ar, 2, 1); e.root(ar, 1) == 2 and d.root(ar, 1) == 1`
    pub fn root(self, ar: PArena<DsuNode<V>>, v: V) -> V = V.nth(self.root_ord(ar, v.ord))

    /// Whether `a` and `b` are in the same set.
    ///
    /// cost: \(O(\log^2 n)\)
    /// traps: never
    /// example: `use std.persistent.{PArena}; domain V = 0..3; var ar = PArena<DsuNode<V>>(); let d = PersistentDsu<V>.new(mut ar); let e = d.unite(mut ar, 0, 1); e.same(ar, 0, 1) and not d.same(ar, 0, 1)`
    pub fn same(self, ar: PArena<DsuNode<V>>, a: V, b: V) -> Bool =
        self.root_ord(ar, a.ord) == self.root_ord(ar, b.ord)

    /// \(O(1)\). This version read through the arena it lives in: a lent view that walks and
    /// prints its sets like any container.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `use std.persistent.{PArena}; domain V = 0..3; var ar = PArena<DsuNode<V>>(); let d = PersistentDsu<V>.new(mut ar).unite(mut ar, 2, 1); "{d.within(ar)}" == "0 2 2"`
    pub fn within(
        self,
        ar: PArena<DsuNode<V>>,
    ) -> lends(self, ar) PersistentDsuWithin<V> = PersistentDsuWithin(ar, self)

    /// The number of positions in `v`'s set, `v` included.
    ///
    /// cost: \(O(\log^2 n)\)
    /// traps: never
    /// example: `use std.persistent.{PArena}; domain V = 0..3; var ar = PArena<DsuNode<V>>(); let d = PersistentDsu<V>.new(mut ar); let e = d.unite(mut ar, 0, 1); e.size(ar, 1) == 2 and d.size(ar, 1) == 1`
    pub fn size(self, ar: PArena<DsuNode<V>>, v: V) -> Int =
        self.leaf(ar, self.root_ord(ar, v.ord))._size

    /// A new version with the sets of `a` and `b` merged; `self` is unchanged. Merging keeps the
    /// larger set's root, `a`'s root on equal sizes. When `a` and `b` are already one set it
    /// returns `self` and allocates nothing.
    ///
    /// cost: \(O(\log^2 n)\) time and \(O(\log n)\) arena nodes
    /// traps: never
    /// example: `use std.persistent.{PArena}; domain V = 0..3; var ar = PArena<DsuNode<V>>(); let d = PersistentDsu<V>.new(mut ar); let e = d.unite(mut ar, 0, 1); let f = d.unite(mut ar, 1, 2); f.same(ar, 1, 2) and not f.same(ar, 0, 1) and e.same(ar, 0, 1)`
    pub fn unite(self, mut ar: PArena<DsuNode<V>>, a: V, b: V) -> PersistentDsu<V>:
        var x = self.root_ord(ar, a.ord)
        var y = self.root_ord(ar, b.ord)
        if x == y: return self
        let nx = self.leaf(ar, x)._size
        let ny = self.leaf(ar, y)._size
        if nx < ny: (x, y) = (y, x)
        var root = put(mut ar, _root, 0, V.count, y, DsuNode(_parent: x, _size: ny))
        root = put(mut ar, root, 0, V.count, x, DsuNode(_parent: x, _size: nx + ny))
        PersistentDsu(root)

    fn leaf(self, ar: PArena<DsuNode<V>>, i: Int) -> DsuNode<V>:
        var t = ar.get(_root)
        var (lo, hi) = (0, V.count)
        while hi - lo > 1:
            let mid = (lo + hi) / 2
            if i < mid:
                t = ar.get(t._l!)
                hi = mid
            else:
                t = ar.get(t._r!)
                lo = mid
        t

    fn root_ord(self, ar: PArena<DsuNode<V>>, start: Int) -> Int:
        var x = start
        while true:
            let p = self.leaf(ar, x)._parent
            if p == x: return x
            x = p
        x

// The array where position `i` of `lo..hi` is its own parent with size 1; returns its root node.
fn build<V>(mut ar: PArena<DsuNode<V>>, lo: Int, hi: Int) -> Id<DsuNode<V>>:
    if hi - lo <= 1: return ar.alloc(DsuNode(_parent: lo, _size: 1))
    let mid = (lo + hi) / 2
    let l = build(mut ar, lo, mid)
    let r = build(mut ar, mid, hi)
    ar.alloc(DsuNode(_l: Some(l), _r: Some(r)))

// A copy of the array under `t` (over `lo..hi`) with leaf `i` replaced by `cell`.
fn put<V>(
    mut ar: PArena<DsuNode<V>>,
    t: Id<DsuNode<V>>,
    lo: Int,
    hi: Int,
    i: Int,
    cell: DsuNode<V>,
) -> Id<DsuNode<V>>:
    if hi - lo <= 1: return ar.alloc(cell)
    let mid = (lo + hi) / 2
    let n = ar.get(t)
    if i < mid: return ar.alloc(n with _l: Some(put(mut ar, n._l!, lo, mid, i, cell)))
    ar.alloc(n with _r: Some(put(mut ar, n._r!, mid, hi, i, cell)))

@test
fn potential_dsu_and_rollback_array():
    domain V = 0..6
    var d = PotentialDsu<V>()
    assert d.components == 6 and d.consistent
    assert d.unite(V(0), V(1), 5)
    assert d.unite(V(1), V(2), -2)
    assert d.diff(V(0), V(2)) == 3 and d.diff(V(2), V(0)) == -3
    assert d.diff(V(0), V(3)) == None
    let snap = d.mark()
    assert not d.unite(V(0), V(2), 4)
    assert not d.consistent
    assert d.unite(V(2), V(3), 10)
    assert d.diff(V(0), V(3)) == 13 and d.components == 3
    d.undo_to(snap)
    assert d.consistent and d.components == 4 and d.diff(V(0), V(3)) == None
    assert d.diff(V(0), V(2)) == 3

    var ra = RollbackArray<V, Int>(v => v.ord)
    let m0 = ra.mark()
    ra.set(V(1), 99)
    ra.set(V(1), 42)
    assert ra.get(V(1)) == 42 and ra.get(V(2)) == 2
    ra.undo_to(m0)
    assert ra.get(V(1)) == 1

@test
fn potential_dsu_over_a_group_matches_hidden_values():
    domain V = 0..8
    let hidden = [V] v => (v.ord * 37 + 11) % 16
    var x = PotentialDsu<V, Int>(op: ^)
    var g = PotentialDsu<V, Int>(op: Group<Int>(0, (a, b) => (a + b) % 7, a => (7 - a) % 7))
    for k in 0..20:
        let a = V.nth(k * 5 % 8)
        let b = V.nth(k * 3 % 8)
        assert x.unite(a, b, hidden[b] ^ hidden[a])
        assert g.unite(a, b, (hidden[b] - hidden[a] + 70) % 7)
    for a in V:
        for b in V:
            if let w = x.diff(a, b): assert w == hidden[b] ^ hidden[a]
            if let w = g.diff(a, b): assert w == (hidden[b] - hidden[a] + 70) % 7
    assert x.components == g.components

@test
fn unite_and_find():
    domain V = 1..=6
    var d = Dsu<V>()
    assert d.components == 6
    assert d.unite(V(1), V(2))
    assert d.unite(V(3), V(4))
    assert not d.unite(V(2), V(1))
    assert d.same(V(1), V(2)) and not d.same(V(1), V(3))
    assert d.unite(V(2), V(4))
    assert d.size(V(3)) == 4 and d.size(V(5)) == 1
    assert d.components == 3

@test
fn agrees_with_labels_on_random_unions():
    domain V = 0..12
    var d = Dsu<V>()
    var label = [V] v => v.ord
    for _ in 0..40:
        let a = V.nth(rand(0, 11))
        let b = V.nth(rand(0, 11))
        let merged = label[a] != label[b]
        assert d.unite(a, b) == merged
        let (la, lb) = (label[a], label[b])
        for v in V:
            if label[v] == lb: label[v] = la
        for v in V:
            assert d.same(a, v) == (label[v] == la)

@test
fn undo_to_returns_to_every_mark():
    domain V = 0..10
    var d = Dsu<V>()
    var marks: List<Mark> = []
    var reps: List<List<V>> = []
    var parts: List<Int> = []
    for step in 0..30:
        if step % 5 == 0:
            marks.push(d.mark())
            reps.push([d.root(v) for v in V])
            parts.push(d.components)
        d.unite(V.nth(rand(0, 9)), V.nth(rand(0, 9)))
    var i = marks.len - 1
    while i >= 0:
        d.undo_to(marks[i])
        assert [d.root(v) for v in V] == reps[i] and d.components == parts[i]
        i -= 1

@test
fn groups_partitions_all_vertices_by_component():
    domain V = 1..=7
    var d = Dsu<V>()
    assert d.groups().len == 7
    assert [g.len for g in d.groups()] == [1, 1, 1, 1, 1, 1, 1]
    d.unite(V(1), V(3))
    d.unite(V(3), V(6))
    let snap = d.mark()
    d.unite(V(2), V(5))
    d.unite(V(5), V(7))
    let gs = d.groups()
    assert gs.len == d.components and gs.len == 3
    var flat: List<V> = []
    for g in gs:
        assert not g.is_empty
        for v in g:
            assert d.same(v, g[0])
            flat.push(v)
        assert g.len == d.size(g[0])
    assert flat.sorted() == V.collect()
    d.undo_to(snap)
    assert d.groups().len == 5 and d.components == 5
    for v in V: d.unite(V(1), v)
    assert d.groups() == [V.collect()]

@test
fn merge_says_which_root_stayed():
    domain V = 0..6
    var d = Dsu<V>()
    var total = [V] v => v.ord
    for (a, b) in [(0, 1), (2, 3), (1, 3), (0, 2), (4, 5)]:
        if let (kept, merged) = d.merge(V(a), V(b)):
            assert d.root(kept) == kept and d.root(merged) == kept
            total[kept] += total[merged]
        else:
            assert (a, b) == (0, 2)
    assert total[d.root(V(0))] == 6 and total[d.root(V(5))] == 9 and d.components == 2

@test
fn values_follow_merges_and_roll_back():
    domain V = 0..8
    var d = DsuOf<V, Int>(v => v.ord, (x, y) => x + y)
    var label = [V] v => v
    var total = [V] v => v.ord
    var saved_label = [V] v => v
    var saved_total = [V] v => 0
    var snap = d.mark()
    for step in 0..24:
        if step == 12:
            snap = d.mark()
            for v in V:
                saved_label[v] = label[v]
                saved_total[v] = total[v]
        let a = V.nth(rand(0, 7))
        if step % 4 == 3:
            let x = rand(-5, 5)
            d.set(a, x)
            total[label[a]] = x
        else:
            let b = V.nth(rand(0, 7))
            let (la, lb) = (label[a], label[b])
            assert d.unite(a, b) == (la != lb)
            if la != lb:
                total[la] += total[lb]
                for v in V:
                    if label[v] == lb: label[v] = la
        for v in V:
            assert d.get(v) == total[label[v]]
    d.undo_to(snap)
    for v in V:
        assert d.get(v) == saved_total[saved_label[v]]
        for u in V:
            assert d.same(u, v) == (saved_label[u] == saved_label[v])

@test
fn a_directional_join_keeps_the_second_value():
    domain V = 1..=4
    var d = DsuOf<V, ?V>(v => None, (_, b) => b)
    d.set(V(2), Some(V(1)))
    assert d.unite(V(3), V(2)) and d.get(V(3)) == Some(V(1))
    let snap = d.mark()
    d.set(V(4), Some(V(4)))
    if let (kept, merged) = d.merge(V(4), V(3)):
        assert d.root(merged) == kept
    assert d.get(V(2)) == Some(V(1)) and d.components == 2
    d.undo_to(snap)
    assert d.get(V(4)) == None and d.get(V(2)) == Some(V(1)) and d.components == 3

@test
fn parity_matches_a_brute_colouring_and_rolls_back():
    domain V = 0..7
    var d = ParityDsu<V>()
    var label = [V] v => v
    var side = [V] v => false
    var conflicts = 0
    var saved_label = [V] v => v
    var saved_side = [V] v => false
    var saved_conflicts = 0
    var snap = d.mark()
    for step in 0..30:
        if step == 15:
            snap = d.mark()
            for v in V:
                saved_label[v] = label[v]
                saved_side[v] = side[v]
            saved_conflicts = conflicts
        let a = V.nth(rand(0, 6))
        let b = V.nth(rand(0, 6))
        let differ = rand(0, 1) == 1
        let (la, lb) = (label[a], label[b])
        if la == lb:
            let ok = (side[a] != side[b]) == differ
            if not ok: conflicts += 1
            assert d.unite(a, b, differ:) == ok
        else:
            assert d.unite(a, b, differ:)
            let flip = (side[a] != side[b]) != differ
            for v in V:
                if label[v] == lb:
                    label[v] = la
                    side[v] = side[v] != flip
        assert d.consistent == (conflicts == 0)
        for u in V:
            for v in V:
                let want: ?Bool = if label[u] == label[v]: Some(side[u] != side[v]) else: None
                assert d.diff(u, v) == want
    d.undo_to(snap)
    assert d.consistent == (saved_conflicts == 0)
    for u in V:
        for v in V:
            let want: ?Bool = if saved_label[u] == saved_label[v]: Some(
                saved_side[u] != saved_side[v]
            )
                else: None
            assert d.diff(u, v) == want

@test
fn roots_and_values_yield_one_entry_per_component():
    domain V = 0..6
    var d = Dsu<V>()
    let _ = d.unite(V(0), V(2))
    let _ = d.unite(V(2), V(4))
    let _ = d.unite(V(1), V(3))
    let rs = d.roots().collect()
    assert rs.len == 3
    for r in rs: assert d.root(r) == r
    var w = DsuOf<V, Int>(v => v.ord + 1, +)
    let _ = w.unite(V(0), V(2))
    let _ = w.unite(V(2), V(4))
    let _ = w.unite(V(1), V(3))
    assert w.roots().collect().len == 3
    var vs = w.values.collect()
    vs.sort()
    assert vs == [6, 6, 9]

impl Show for Dsu<V: Domain + Show>:
    fn show(d):
        var out = ""
        for v in V:
            var x = v.ord
            while d.p[x] >= 0: x = d.p[x]
            if not out.is_empty: out += " "
            out += "{V.nth(x)}"
        out

impl Show for DsuOf<V: Show, T>:
    fn show(d):
        var out = ""
        for v in V:
            var x = v.ord
            while d.p[x] >= 0: x = d.p[x]
            if not out.is_empty: out += " "
            out += "{V.nth(x)}"
        out

@test
fn parity_dsu_components_and_groups_track_merges_and_undo():
    domain V = 0..5
    var d = ParityDsu<V>()
    assert d.components == 5
    d.unite(V(4), V(1))
    d.unite(V(1), V(2), differ: false)
    d.unite(V(2), V(4), differ: false)
    assert d.components == 3 and not d.consistent
    assert d.groups() == [[V(0)], [V(1), V(2), V(4)], [V(3)]]
    let m = d.mark()
    d.unite(V(0), V(3))
    assert d.components == 2
    d.undo_to(m)
    assert d.components == 3 and d.groups().len == 3

impl Show for Mark:
    /// The number of logged writes it remembers, as `mark k`.
    ///
    /// example: `var a = RollbackArray<0..2, Int>(init: _ => 0); a.set(0, 5); "{a.mark()}" == "mark 1"`
    fn show(m) = "mark {m.at}"

impl Show for RollbackArray<D, T: Show>:
    /// The current values in key order, space-separated.
    ///
    /// example: `var a = RollbackArray<0..3, Int>(init: i => Int(i)); a.set(1, 7); "{a}" == "0 7 2"`
    fn show(a):
        var out = ""
        for i in D:
            if not out.is_empty: out += " "
            out += "{a.data[i]}"
        out

impl Show for DsuNode<V>:
    /// Its parent position and set size, as `parent p, size s`.
    ///
    /// example: `"{DsuNode<0..2>()}" == "parent 0, size 0"`
    fn show(n) = "parent {n._parent}, size {n._size}"

/// A `PersistentDsu` version read through its `PArena`, from `d.within(ar)`. It lends both, so it
/// lives no longer than either and copies nothing.
///
/// example: `use std.persistent.{PArena}; domain V = 0..4; var ar = PArena<DsuNode<V>>(); let d = PersistentDsu<V>.new(mut ar); let e = d.unite(mut ar, 1, 3); "{e.within(ar)}" == "0 1 2 1"`
pub struct PersistentDsuWithin<V: Domain>(ar: PArena<DsuNode<V>>, dsu: PersistentDsu<V>):
    /// The number of positions, `V.count`.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `use std.persistent.{PArena}; domain V = 0..3; var ar = PArena<DsuNode<V>>(); PersistentDsu<V>.new(mut ar).within(ar).len == 3`
    @get pub fn len(self) -> Int = V.count

    /// Whether `V` has no position.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `use std.persistent.{PArena}; domain V = 0..3; var ar = PArena<DsuNode<V>>(); not PersistentDsu<V>.new(mut ar).within(ar).is_empty`
    @get pub fn is_empty(self) -> Bool = V.count == 0

    /// Visit every position with its set's representative, as `root` gives it.
    ///
    /// cost: \(O(n \log^2 n)\)
    /// order: increasing position
    /// traps: never
    /// example: `use std.persistent.{PArena}; domain V = 0..3; var ar = PArena<DsuNode<V>>(); let d = PersistentDsu<V>.new(mut ar).unite(mut ar, 0, 2); d.within(ar).items.collect() == [(0, 0), (1, 1), (2, 0)]`
    @get pub fn items(self) -> yields lends(self) (V, V):
        for v in V: yield (v, dsu.root(ar, v))

impl Show for PersistentDsuWithin<V: Show>:
    /// Each position's representative, in position order, as `Dsu` prints.
    ///
    /// example: `use std.persistent.{PArena}; domain V = 0..3; var ar = PArena<DsuNode<V>>(); "{PersistentDsu<V>.new(mut ar).within(ar)}" == "0 1 2"`
    fn show(w):
        var out = ""
        for (_, r) in w.items:
            if not out.is_empty: out += " "
            out += "{r}"
        out

impl Show for PersistentDsu<V>:
    /// The arena node this version's tree is rooted at, as `version at node i`; read a version's
    /// sets with `root(ar, v)`, which needs the arena.
    ///
    /// example: `use std.persistent.{PArena}; domain V = 0..3; var ar = PArena<DsuNode<V>>(); "{PersistentDsu<V>.new(mut ar)}" == "version at node 4"`
    fn show(d) = "version at node {d._root.raw}"

// Follow parent links without path compression, including during rollback.
impl Inspect for Dsu<V: Domain + Inspect>:
    fn inspect(self, mut out: Str, fmt: Fmt):
        out.append("Dsu(components={self.components}, roots=[")
        for i in 0..min(V.count, 16):
            if i > 0: out.append(", ")
            var x = i
            while self.p[x] >= 0: x = self.p[x]
            V.nth(x).inspect(mut out, fmt)
        if V.count > 16: out.append(", ...")
        out.append("])")
