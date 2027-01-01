//! Open-addressing hash map for `Int` keys with splitmix64 salting.
//!
//! start: `Counter`, `FlatMap`, `push`, `pop`
//! example: `let c = Counter(['a', 'b', 'a']); c['a'] == 2 and c['z'] == 0 and c.len == 2`
//!
//! `FlatMap<V>` stores keys, values, and occupancy states in flat parallel arrays with
//! linear probing and power-of-two capacity, avoiding per-node heap allocations when
//! built-in `HashMap<Int, V>` overhead matters.
use std.algebra.{desc}
use std.hash.{Hash, HashMap, HashSet, splitmix64}
use std.range.{Len}
use std.seq.{IndexGet, Seq, Track, sum}
use std.show.{Fmt, Inspect}

// Slot states: 0 = empty, 1 = occupied; `remove` uses backward-shift deletion (no tombstones).
/// Flat open-addressing hash map from `Int` keys to `V`, salted with `splitmix64`.
/// `get`, `contains`, `set`, `remove`, and `get_or_insert` are \(O(1)\) expected.
///
/// example: `var m = FlatMap(0); m.set(3, 7); m.get(3) == Some(7)`
pub struct FlatMap<V: Clone>:
    var ks: List<Int>
    var vs: List<V>
    var state: List<Int>
    default_val: V
    salt: U64
    var live: Int
    var used: Int

    /// [rename] Create an empty `FlatMap<V>` sized for at least `cap` entries (replaces `with_capacity`).
    ///
    /// `default_val` fills the value slots that hold no entry; no method returns it, so any
    /// value of `V` works. The table is a power of two at least twice `cap`, so `cap` entries
    /// fit without a rehash; a `cap` below 1 gives the smallest table.
    ///
    /// cost: \(O(\mathit{cap})\)
    /// traps: never
    /// example: `var m: FlatMap<Int> = FlatMap(0); m.len == 0`
    pub fn new(var default_val: V, cap: Int = 16) -> FlatMap<V>:
        var size = 2
        while size < 2 * cap: size *= 2
        FlatMap(
            List.filled(size, 0),
            List.filled(size, default_val),
            List.filled(size, 0),
            default_val,
            splitmix64(U64(size) ^ U64(0x5bd1e995)),
            0,
            0,
        )

    /// Number of live key-value pairs.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var m = FlatMap(0); m.set(1, 5); m.set(1, 6); m.len == 1`
    @get pub fn len(self) -> Int:
        live

    /// Whether the map has no live entries.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `FlatMap(0).is_empty == true`
    @get pub fn is_empty(self) -> Bool:
        live == 0

    /// Remove all entries while keeping allocated capacity.
    ///
    /// cost: \(O(\mathit{capacity})\)
    /// traps: never
    /// example: `var m = FlatMap(0); m.set(1, 5); m.clear(); m.get(1) == None`
    pub fn clear(mut self):
        for i in 0..state.len: state[i] = 0
        live = 0
        used = 0

    fn slot(self, k: Int) -> Int:
        let h = splitmix64(U64(k) ^ salt)
        Int(h & U64(state.len - 1))

    fn rehash(mut self, new_cap: Int):
        var old_k = List.filled(new_cap, 0)
        var old_v = List.filled(new_cap, default_val)
        var old_s = List.filled(new_cap, 0)
        swap(mut ks, mut old_k)
        swap(mut vs, mut old_v)
        swap(mut state, mut old_s)
        live = 0
        used = 0
        for i in 0..old_s.len:
            if old_s[i] == 1:
                self.set(old_k[i], old_v[i].clone())

    /// Look up `k`, returning `None` if absent.
    ///
    /// cost: \(O(1)\) expected
    /// traps: never
    /// example: `var m = FlatMap(0); m.set(5, 50); m.get(5) == Some(50) and m.get(6) == None`
    pub fn get(self, k: Int) -> lends ?V:
        let mask = state.len - 1
        var i = self.slot(k)
        unchecked:
            while state[i] != 0:
                if state[i] == 1 and ks[i] == k: return vs[i]
                i = (i + 1) & mask
        None

    /// Insert or overwrite `k -> v`.
    ///
    /// When the table would pass half full it doubles and every entry is rehashed.
    ///
    /// cost: \(O(1)\) expected amortized
    /// traps: never
    /// example: `var m = FlatMap(0); m.set(1, 5); m.set(1, 6); m.get(1) == Some(6)`
    pub fn set(mut self, k: Int, var v: V):
        if (used + 1) * 10 >= state.len * 7:
            let next_cap = if live * 4 < state.len: state.len else: state.len * 2
            self.rehash(next_cap)
        let mask = state.len - 1
        var i = self.slot(k)
        var tomb = -1
        unchecked:
            while state[i] != 0:
                if state[i] == 1 and ks[i] == k:
                    vs[i] = v
                    return
                if state[i] == 2 and tomb < 0: tomb = i
                i = (i + 1) & mask
            let dst = if tomb >= 0: tomb else: i
            if state[dst] == 0: used += 1
            ks[dst] = k
            vs[dst] = v
            state[dst] = 1
        live += 1

    /// Return the value for `k`, inserting `v` first if `k` is absent.
    ///
    /// A present `k` keeps its value; `v` is then ignored.
    ///
    /// cost: \(O(1)\) expected amortized
    /// traps: never
    /// example: `var m = FlatMap(0); m.get_or_insert(4, 7) == 7 and m.get_or_insert(4, 9) == 7`
    pub fn get_or_insert(mut self, k: Int, var v: V) -> lends V:
        if let cur = self.get(k): return cur
        self.set(k, v)
        self.get(k)!

    /// Remove `k` if present; returns its old value or `None`.
    ///
    /// cost: \(O(1)\) expected
    /// traps: never
    /// example: `var m = FlatMap(0); m.set(2, 9); m.remove(2) == Some(9) and m.remove(2) == None`
    pub fn remove(mut self, k: Int) -> ?V:
        let mask = state.len - 1
        var i = self.slot(k)
        unchecked:
            while state[i] != 0:
                if state[i] == 1 and ks[i] == k:
                    state[i] = 2
                    live -= 1
                    return vs.replace(i, default_val.clone())
                i = (i + 1) & mask
        None

    /// Reserve space for at least `cap` entries without rehashing.
    ///
    /// Entries are kept; a `cap` the table already fits does nothing.
    ///
    /// cost: \(O(\mathit{cap})\) when the table grows, \(O(1)\) otherwise
    /// traps: never
    /// example: `var m = FlatMap(0); m.set(1, 2); m.reserve(1000); m.get(1) == Some(2)`
    pub fn reserve(mut self, cap: Int):
        var size = state.len
        while size < 2 * cap: size *= 2
        if size > state.len: self.rehash(size)

    /// Move the map's contents out in \(O(1)\), leaving `self` empty.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var m = FlatMap(0); m.set(1, 2); let t = m.take(); m.is_empty and t.get(1) == Some(2)`
    pub fn take(mut self) -> FlatMap<V>:
        var k2 = List.filled(2, 0)
        var v2 = List.filled(2, default_val)
        var s2 = List.filled(2, 0)
        swap(mut ks, mut k2)
        swap(mut vs, mut v2)
        swap(mut state, mut s2)
        let out = FlatMap(k2, v2, s2, default_val.clone(), salt, live, used)
        live = 0
        used = 0
        out

    /// \(O(1)\) to make. Yields every live `(key, val)` pair.
    ///
    /// The order is the table's slot order, which depends on the per-map salt: it is fixed
    /// while the map is unchanged and agrees with `keys` and `values`, but no program should
    /// depend on it. Sort when the order matters.
    ///
    /// cost: \(O(1)\) to make, \(O(\mathit{capacity})\) to walk
    /// empty: `var m: FlatMap<Int> = FlatMap(0); m.items.collect() == []`
    /// order: unspecified slot order, the same as `keys` and `values` while unchanged
    /// traps: never
    /// example: `var m = FlatMap(0); m.set(2, 20); m.set(1, 10); m.items.sorted() == [(1, 10), (2, 20)]`
    @get pub fn items(self) -> yields lends(self) (Int, V):
        for i in 0..state.len:
            if state[i] == 1: yield (ks[i], vs[i])

    /// The keys, one per entry.
    ///
    /// cost: \(O(1)\) to make, \(O(\mathit{capacity})\) to walk
    /// empty: `var m: FlatMap<Int> = FlatMap(0); m.keys.collect() == []`
    /// order: unspecified slot order, the same as `items`
    /// traps: never
    /// example: `var m = FlatMap(0); m.set(2, 20); m.set(1, 10); m.keys.sorted() == [1, 2]`
    @get pub fn keys(self) -> yields lends Int:
        for i in 0..state.len:
            if state[i] == 1: yield ks[i]

    /// The values, one per entry.
    ///
    /// cost: \(O(1)\) to make, \(O(\mathit{capacity})\) to walk
    /// empty: `var m: FlatMap<Int> = FlatMap(0); m.values.collect() == []`
    /// order: unspecified slot order, the same as `items`
    /// traps: never
    /// example: `var m = FlatMap(0); m.set(2, 20); m.set(1, 10); m.values.sorted() == [10, 20]`
    @get pub fn values(self) -> yields lends V:
        for i in 0..state.len:
            if state[i] == 1: yield vs[i]

    /// Merge all entries from `other` into `self` (emptying `other`), combining collisions with `join` or overwriting.
    ///
    /// For a key in both maps the result is `join(self's value, other's value)`, or `other`'s
    /// value when `join` is `None`. The smaller map is drained into the larger, so the
    /// argument order of `join` and the overwrite rule hold whichever side is moved.
    ///
    /// cost: \(O(\min(\lvert \mathit{self} \rvert, \lvert \mathit{other} \rvert))\) expected
    /// empty: `var a = FlatMap(0); a.set(1, 10); var b: FlatMap<Int> = FlatMap(0); a.absorb(mut b); a.len == 1 and a.get(1) == Some(10)`
    /// traps: never
    /// example: `var a = FlatMap(0); a.set(1, 10); var b = FlatMap(0); b.set(1, 5); b.set(2, 7); a.absorb(mut b, join: (x, y) => x + y); a.get(1) == Some(15) and a.get(2) == Some(7) and b.is_empty`
    /// example: `var a = FlatMap(0); a.set(1, 10); var b = FlatMap(0); b.set(1, 5); a.absorb(mut b); a.get(1) == Some(5)`
    /// example: `var a = FlatMap(0); a.set(1, 10); var b = FlatMap(0); b.set(1, 5); b.set(2, 7); a.absorb(mut b); a.get(1) == Some(5) and a.len == 2 and b.is_empty`
    pub fn absorb(mut self, mut other: FlatMap<V>, join: ?((V, V) -> V) = None):
        if live < other.live:
            let mine = self.take()
            self = other.take()
            for i in 0..mine.state.len:
                if mine.state[i] == 1:
                    let k = mine.ks[i]
                    let v = mine.vs[i].clone()
                    if let cur = self.get(k):
                        if let f = join: self.set(k, f(v, cur))
                    else: self.set(k, v)
            return
        for i in 0..other.state.len:
            if other.state[i] == 1:
                let k = other.ks[i]
                let v = other.vs[i].clone()
                if let f = join:
                    if let cur = self.get(k): self.set(k, f(cur, v))
                    else: self.set(k, v)
                else: self.set(k, v)
        other.clear()

impl<V: Clone> Contains<Int> for FlatMap<V>:
    /// Whether `k` is currently present.
    ///
    /// cost: \(O(1)\) expected
    /// traps: never
    /// example: `var m = FlatMap(0); m.set(-3, 1); m.contains(-3) and not m.contains(3)`
    fn contains(self, k: Int) -> Bool = self.get(k) != None

/// Count occurrences of each key in a hash bag (unordered multiset), or store a weight per key.
///
/// Use `var c = Counter(xs)` to change counts. Read with `c[k]`, add a signed amount with
/// `c.add(k, delta)`, or replace the count with `c.set(k, value)`. For `Int` counts (the
/// default), `push(k)` adds one and `pop(k)` subtracts one, as required by `Track<K>`.
///
/// Missing keys read as `init` (normally zero) without inserting. Returning a key to `init`
/// removes it, so `len` counts keys whose value differs from `init`. Reads and updates
/// take \(O(1)\) expected amortized time. For sorted keys, see [`SortedBag`].
///
/// example: `var c = Counter([3, 1, 3]); c.push(1); c.pop(3); (c[1], c[3]) == (2, 1)`
/// example: `var c = Counter<Char>(); c.add('a', 3); c.add('a', -1); c['a'] == 2`
/// example: `var c = Counter([3, 1, 3]); c.set(3, 0); (c[3], c.len) == (0, 1)`
pub struct Counter<K: Hash + Eq + Clone, V: Add + Eq + Default + Clone = Int>:
    _len: Int
    var m: HashMap<K, V>
    init: V

    /// Count each element of `xs`, as Python's `Counter(xs)` does; `Counter()` starts empty.
    ///
    /// Missing keys read as `init`, by name only, which is zero unless given:
    /// `Counter<Int, Int>(init: -1)`.
    ///
    /// cost: \(O(n)\) expected
    /// empty: `var c: Counter<Char, Int> = Counter(); c.len == 0`
    /// traps: never
    /// example: `let c = Counter(['a', 'b', 'a']); c['a'] == 2 and c['z'] == 0 and c.len == 2`
    /// example: `var c: Counter<Char, Int> = Counter(); c.get('z') == 0 and c.len == 0`
    pub fn new(xs: Seq<K> = List<K>(); var init: V = V.default()) -> Counter<K, V>:
        var c = Counter(0, HashMap<K, V>(), init)
        for x in xs: c.add(x, V(1))
        c

    /// Count occurrences of each element in `xs`.
    ///
    /// The result has `init` `0`, so a key that never occurs reads `0`.
    ///
    /// cost: \(O(n)\) expected
    /// empty: `let c: Counter<Int, Int> = Counter.of([]); c.len == 0`
    /// traps: never
    /// example: `let c = Counter.of(['a', 'b', 'a']); c.get('a') == 2 and c.get('c') == 0`
    pub fn of(xs: List<K>) -> Counter<K, Int>:
        var c: Counter<K, Int> = Counter(0, HashMap<K, Int>(), 0)
        for x in xs: c.add(x, 1)
        c

    /// Number of keys with a stored entry.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `Counter.of([3, 1, 3]).len == 2`
    @get pub fn len(self) -> Int:
        m.len

    /// Whether no keys are stored.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `Counter.of([1]).is_empty == false`
    @get pub fn is_empty(self) -> Bool:
        m.len == 0

    /// Value stored for `k`, or `init` if absent (does not insert).
    ///
    /// `c[k]` calls this.
    ///
    /// cost: \(O(1)\) expected
    /// traps: never
    /// example: `let c = Counter.of([5, 5]); c[5] == 2 and c[6] == 0 and c.len == 1`
    pub fn get(self, k: K) -> lends V:
        if let v = m.get(k): return v
        init

    /// Set the value of `k` to `v`, removing the key if `v == init`.
    ///
    /// cost: \(O(1)\) expected amortized
    /// traps: never
    /// example: `var c = Counter(['a']); c.set('a', 4); c['a'] == 4`
    /// example: `var c = Counter(['a']); c.set('a', 0); c.is_empty == true`
    pub fn set(mut self, k: K, var v: V) where V: Eq:
        if v == init:
            m.remove(k)
            return
        m[k] = v

    /// Add `delta` to `k`'s value, removing `k` if the result equals `init`.
    ///
    /// An absent key starts from `init`. Use a negative `delta` to subtract.
    ///
    /// cost: \(O(1)\) expected amortized
    /// traps: never (overflow wraps in release, traps in debug)
    /// example: `var c: Counter<Char, Int> = Counter(); c.add('x', 2); c['x'] == 2`
    /// example: `var c: Counter<Char, Int> = Counter(); c.add('x', 2); c.add('x', -2); c.len == 0`
    pub fn add(mut self, k: K, delta: V) where V: Eq:
        if init != V.default():
            self.set(k, self.get(k) + delta)
            return
        // `+=` starts an absent key at `V(0)`, which is `init` here: one lookup.
        let p = mut m[k]
        p += delta
        let gone = p == init
        if gone: m.remove(k)

    /// Remove `k` and return its previous value, or `None` if absent.
    ///
    /// cost: \(O(1)\) expected
    /// traps: never
    /// example: `var c = Counter.of(['a', 'a']); c.remove('a') == Some(2) and c.remove('a') == None`
    pub fn remove(mut self, k: K) -> ?V:
        m.remove(k)

    /// Reserve space for at least `cap` keys.
    ///
    /// cost: \(O(\mathit{cap})\) when the table grows, \(O(1)\) otherwise
    /// traps: never
    /// example: `var c = Counter.of([1]); c.reserve(100); c[1] == 1`
    pub fn reserve(mut self, cap: Int):
        if cap >= 0: m.reserve(cap)

    /// Remove all entries.
    ///
    /// cost: \(O(n)\)
    /// traps: never
    /// example: `var c = Counter.of([1, 2]); c.clear(); c.len == 0 and c[1] == 0`
    pub fn clear(mut self):
        m.clear()

    /// Move contents out in \(O(1)\), leaving `self` empty.
    ///
    /// The `init` of `self` is unchanged.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var c = Counter.of([1]); let d = c.take(); c.is_empty and d[1] == 1`
    pub fn take(mut self) -> Counter<K, V>:
        var m2 = HashMap<K, V>()
        swap(mut m, mut m2)
        Counter(0, m2, init.clone())

    /// Merge all entries from `other` into `self` by adding values (emptying `other`).
    ///
    /// Stored values are added: a key stored in both ends at the sum of the two, a key stored in
    /// one keeps that value, and a sum equal to `init` is removed. Absent keys contribute
    /// nothing (not `init`), which keeps the result the same whichever side is drained.
    ///
    /// cost: \(O(\min(\lvert \mathit{self} \rvert, \lvert \mathit{other} \rvert))\) expected
    /// empty: `var a = Counter.of(['x']); var b: Counter<Char, Int> = Counter(); a.absorb(mut b); a['x'] == 1 and a.len == 1`
    /// traps: never (overflow wraps in release, traps in debug)
    /// example: `var a = Counter.of(['x', 'y']); var b = Counter.of(['y', 'z']); a.absorb(mut b); a['y'] == 2 and a.len == 3 and b.len == 0`
    /// example: `var a = Counter.of(['x']); var b = Counter.of(['x', 'y', 'z']); a.absorb(mut b); a['x'] == 2 and a.len == 3 and b.len == 0`
    pub fn absorb(mut self, mut other: Counter<K, V>):
        if m.len < other.m.len:
            let mine = self.take()
            self = other.take()
            other = mine
        for (k, v) in other.m.items:
            if let cur = m.get(k): self.set(k, cur + v)
            else: self.set(k, v.clone())
        other.clear()

    /// Sum of all stored values.
    ///
    /// Only stored entries count; `init` is not added for absent keys.
    ///
    /// cost: \(O(n)\)
    /// empty: `var c: Counter<Char, Int> = Counter(); c.total() == 0`
    /// traps: never (overflow wraps in release, traps in debug)
    /// example: `Counter.of([1, 1, 2]).total() == 3`
    pub fn total(self) -> V where V: Zero:
        let t = V.zero + sum(v.clone() for (_, v) in m.items)
        t

    /// Top `k` entries sorted by descending value.
    ///
    /// A `k` at least `len` returns every entry.
    ///
    /// cost: \(O(n \log n)\)
    /// empty: `var c: Counter<Char, Int> = Counter(); c.most_common(3) == []`
    /// ties: `Counter.of(['c', 'a', 'b', 'a']).most_common(3) == [('a', 2), ('b', 1), ('c', 1)]`
    /// order: descending value; a new `List`, keyed from 0
    /// traps: when `k < 0` or `k >= 2^31`
    /// example: `Counter.of([3, 1, 3, 2, 1, 3]).most_common(2) == [(3, 3), (1, 2)]`
    /// example: `Counter.of(['b', 'a']).most_common(5) == [('a', 1), ('b', 1)]`
    pub fn most_common(self, k: Len) -> List<(K, V)> where K: Ord, V: Ord, V: Clone:
        var es: List<(K, V)> = [(k.clone(), v.clone()) for (k, v) in m.items]
        es = es.sorted(by: e => e.0)
        es = es.sorted(by: e => desc(e.1))
        let out: List<(K, V)> = [es[i].clone() for i in 0..min(k, es.len)]
        out

    /// \(O(1)\) to make. Yields every stored `(key, val)` pair.
    ///
    /// cost: \(O(1)\) to make, \(O(1)\) per step
    /// empty: `var c: Counter<Char, Int> = Counter(); c.items.collect() == []`
    /// order: unspecified hash order, the same as `keys` and `values` while unchanged
    /// traps: never
    /// example: `Counter.of([2, 1, 2]).items.sorted() == [(1, 1), (2, 2)]`
    @get pub fn items(self) -> yields lends(self) (K, V):
        for (k, v) in m.items: yield (k, v)

    /// The keys, one per distinct element.
    ///
    /// cost: \(O(1)\) to make, \(O(1)\) per step
    /// empty: `var c: Counter<Char, Int> = Counter(); c.keys.collect() == []`
    /// order: unspecified hash order, the same as `items`
    /// traps: never
    /// example: `Counter.of([2, 1, 2]).keys.sorted() == [1, 2]`
    @get pub fn keys(self) -> yields lends K:
        for (k, _) in m.items: yield k

    /// The counts, one per key.
    ///
    /// cost: \(O(1)\) to make, \(O(1)\) per step
    /// empty: `var c: Counter<Char, Int> = Counter(); c.values.collect() == []`
    /// order: unspecified hash order, the same as `items`
    /// traps: never
    /// example: `Counter.of([2, 1, 2]).values.sorted() == [1, 2]`
    @get pub fn values(self) -> yields lends V:
        for (_, v) in m.items: yield v

/// `c[k]`: the count of `k`, `init` when absent, read without inserting.
impl<K: Hash + Eq + Clone, V: Add + Eq + Default + Clone> IndexGet<K, V> for Counter<K, V>:
    fn at(self, k: K) -> lends V = self.get(k)

impl<K: Hash + Eq + Clone, V: Add + Eq + Default + Clone> IndexSet<K, V> for Counter<K, V>:
    fn set(mut self, k: K, var v: V):
        self.set(k, v)

impl<K: Hash + Eq + Clone, V: Add + Eq + Default + Clone> Contains<K> for Counter<K, V>:
    /// Whether `k` currently has a stored entry.
    ///
    /// cost: \(O(1)\) expected
    /// traps: never
    /// example: `let c = Counter.of([5]); c.contains(5) and not c.contains(6)`
    fn contains(self, k: K) -> Bool:
        m.get(k) != None

/// Count one more `x`: `c.add(x, 1)`, so a `Counter` fills like a bag.
///
/// cost: \(O(1)\) expected
/// traps: never
/// example: `var c = Counter.of([2, 1, 2]); c.push(1); c[1] == 2`
@lint(
    counter_by_map,
    from: "var m: Map<K, Int> = Map()\nfor y in xs:\n    m[x] = (m.get(x) ?? 0) + 1",
    to: "var m = Counter<K>()\nfor y in xs:\n    m.push(x)",
    holes: "K, xs",
)
@lint(
    counter_by_map,
    from: "var m: HashMap<K, Int> = HashMap()\nfor y in xs:\n    m[x] = (m.get(x) ?? 0) + 1",
    to: "var m = Counter<K>()\nfor y in xs:\n    m.push(x)",
    holes: "K, xs",
)
pub fn push<K: Hash + Eq>(mut self: Counter<K, Int>, x: K) where K: Clone:
    self.add(x, 1)

/// Count one fewer `x`: `c.add(x, -1)`, the undo of `push`.
///
/// cost: \(O(1)\) expected
/// traps: never
/// example: `var c = Counter.of([2, 1, 2]); c.pop(2); c[2] == 1`
pub fn pop<K: Hash + Eq>(mut self: Counter<K, Int>, x: K) where K: Clone:
    self.add(x, -1)

@test
fn flat_map_matches_builtin_hash_map():
    var fm = FlatMap<Int>(0)
    var ref = HashMap<Int, Int>()
    assert fm.is_empty and fm.len == 0 and fm.get(42) == None
    for _ in 0..300:
        let k = rand(-40, 40)
        let op = rand(0, 3)
        if op <= 1:
            let v = rand(-100, 100)
            fm.set(k, v)
            ref[k] = v
        elif op == 2:
            assert fm.remove(k) == ref.remove(k)
        else:
            assert fm.get(k) == ref.get(k)
            assert fm.contains(k) == (k in ref)
        assert fm.len == ref.len
    assert fm.get_or_insert(999, 7) == 7
    assert fm.get_or_insert(999, 8) == 7
    fm.clear()
    assert fm.is_empty and fm.get(999) == None

@test
fn hash_map_and_set_erase_clear_and_equality():
    var hm = HashMap<Int, Int>()
    var ord = Map<Int, Int>()
    var hs = Set<Int>()
    var os = Set<Int>()
    for _ in 0..400:
        let k = rand(-30, 30) * 64
        let op = rand(0, 3)
        if op <= 1:
            let v = rand(-100, 100)
            hm[k] = v
            ord[k] = v
            assert hs.insert(k) == os.insert(k)
        elif op == 2:
            assert hm.remove(k) == ord.remove(k)
            assert hs.remove(k) == os.remove(k)
        else:
            assert hm.get(k) == ord.get(k)
            assert (k in hs) == (k in os)
        assert hm.len == ord.len and hs.len == os.len
    var hm2 = HashMap<Int, Int>()
    for (k, v) in ord: hm2[k] = v
    assert hm == hm2
    for x in os: assert x in hs
    var bs = Set<Bool>()
    assert bs.insert(true) and not bs.insert(true) and (true in bs) and not (false in bs)
    assert bs.remove(true) and bs.is_empty
    hm.clear()
    hs.clear()
    assert hm.is_empty and hs.is_empty

@test
fn flat_map_shows_by_key():
    var m = FlatMap(0)
    m.set(7, 70)
    m.set(-2, 5)
    m.set(3, 30)
    assert "{m}" == "-2=5, 3=30, 7=70"
    assert "{FlatMap(0)}" == ""

/// \(O(n)\) expected, \(O(\mathit{distinct})\) memory. How many times each key `by(x)` occurs across `self`, as a `Counter`, so a key that never occurs reads 0.
///
/// cost: \(O(n)\) expected, \(O(\mathit{distinct})\) memory
/// empty: `let a: List<Char> = []; a.tally()['a'] == 0`
/// traps: never
/// example: `"abca".tally()['a'] == 2`
/// example: `[1, 1, 2].tally()[7] == 0`
@lint(
    counter_by_map,
    from: "var m: Map<K, Int> = Map()\nfor x in self:\n    m[x] += 1",
    to: "let m = self.tally()",
    holes: "K",
)
@lint(
    counter_by_map,
    from: "var m: HashMap<K, Int> = HashMap()\nfor x in self:\n    m[x] += 1",
    to: "let m = self.tally()",
    holes: "K",
)
pub fn tally<S: Seq<T>, T, K: Hash + Eq + Clone>(
    self: S,
    by: T -> lends K = x => x,
) -> Counter<K, Int>:
    var out = Counter<K, Int>()
    for x in self:
        out.add(by(x).clone(), 1)
    out

/// `push(x)` adds 1 to `x`'s count and `pop(x)` takes 1 away, so `len` is the number of distinct
/// values in the window.
impl Track<K> for Counter<K: Hash + Eq + Clone, Int>:
    fn push(mut self, x: K):
        self.add(x, 1)
    fn pop(mut self, x: K):
        self.add(x, -1)

@test
fn tally_counts_each_key():
    let t = [3, 1, 3, 3].tally()
    assert t[3] == 3 and t[1] == 1 and t[2] == 0

/// A Counter prints `k=v` in key order on both engines, not in hash order: \(O(n \log n)\).
impl Show for Counter<K: Hash + Eq + Clone + Ord + Show, V: Add + Eq + Default + Clone + Show>:
    fn show(c) where V: Clone:
        var out = ""
        for (k, v) in c.items.sorted(by: e => e.0):
            if not out.is_empty: out += ", "
            out += "{k}={v}"
        out

impl Show for FlatMap<V: Show>:
    fn show(m):
        var out = ""
        for (k, x) in m.items.sorted(by: e => e.0):
            if not out.is_empty: out += ", "
            out += "{k}={x}"
        out

impl Inspect for Counter<K: Hash + Eq + Clone + Inspect, V: Add + Eq + Default + Clone + Inspect>:
    fn inspect(self, mut out: Str, fmt: Fmt):
        out.append("Counter(")
        self.m.inspect(mut out, fmt)
        out.push(')')
