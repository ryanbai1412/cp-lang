//! Ordered maps and sets, as ordinary CP: `Map` and `Set` keep their keys in `<` order in an AVL
//! tree, \(O(\log n)\) a step. Core re-exports both, so no module imports them.
//!
//! start: `Map`, `Set`, `Map.get`, `Map.first_ge`
//! example: `var m = Map<Str, Int>(); m["a"] += 2; m["a"] == 2`
use std.range.{Len}
use std.seq.{Entry, IndexGet, Seq, Sized}
use std.show.{Fmt, Inspect}

/// A missing key traps (R07.12.9).
use std.raw.{check_key}

/// The balanced search tree under `Set` and `Map`: an AVL tree whose nodes are slots of its
/// lists, so a removed node's slot is reused. Keys are in `<` order, each once.
struct OrdTree<K, V>:
    var keys: List<K> = []
    // A freed node's value is `None`: `remove` moved it out.
    var vals: List<?V> = []
    var left: List<Int> = []
    var right: List<Int> = []
    var height: List<Int> = []
    var free: List<Int> = []
    var root: Int = -1
    var n: Int = 0

impl<K, V> OrdTree<K, V>:
    fn key_at(self, t: Int) -> lends ?K:
        if t < 0: None else: Some(keys[t])

    /// The node of the least key, or with `last` the greatest; -1 when empty.
    fn edge(self, last: Bool) -> Int:
        var t = root
        while t >= 0:
            let c = if last: right[t] else: left[t]
            if c < 0: return t
            t = c
        t

    // Leave the next key on top, keeping the path back to its successors.
    fn descend(self, start: Int, mut stack: List<Int>):
        var i = start
        while i >= 0:
            stack.push(i)
            i = left[i]

    /// Walks the nodes in key order.
    fn nodes(self) -> yields Int:
        var stack: List<Int> = []
        self.descend(root, mut stack)
        while let i = stack.pop():
            yield i
            self.descend(right[i], mut stack)

    fn clear(mut self):
        keys.clear()
        vals.clear()
        left.clear()
        right.clear()
        height.clear()
        free.clear()
        root = -1
        n = 0

impl<K: Ord, V> OrdTree<K, V>:
    fn h(self, t: Int) -> Int:
        if t < 0: 0 else: height[t]

    fn fix(mut self, t: Int):
        let a = self.h(left[t])
        let b = self.h(right[t])
        height[t] = if a < b: b + 1 else: a + 1

    fn rot_right(mut self, t: Int) -> Int:
        let l = left[t]
        left[t] = right[l]
        right[l] = t
        self.fix(t)
        self.fix(l)
        l

    fn rot_left(mut self, t: Int) -> Int:
        let r = right[t]
        right[t] = left[r]
        left[r] = t
        self.fix(t)
        self.fix(r)
        r

    fn balance(mut self, t: Int) -> Int:
        self.fix(t)
        let b = self.h(left[t]) - self.h(right[t])
        if b > 1:
            let l = left[t]
            if self.h(left[l]) < self.h(right[l]):
                let c = self.rot_left(l)
                left[t] = c
            return self.rot_right(t)
        if b < -1:
            let r = right[t]
            if self.h(right[r]) < self.h(left[r]):
                let c = self.rot_right(r)
                right[t] = c
            return self.rot_left(t)
        t

    fn node(mut self, var k: K, var v: V) -> Int:
        n += 1
        if let i = free.pop():
            keys[i] = k
            vals[i] = Some(v)
            left[i] = -1
            right[i] = -1
            height[i] = 1
            return i
        keys.push(k)
        vals.push(Some(v))
        left.push(-1)
        right.push(-1)
        height.push(1)
        keys.len - 1

    fn ins(mut self, t: Int, var k: K, var v: V) -> Int:
        if t < 0: return self.node(k, v)
        if k < keys[t]:
            let c = self.ins(left[t], k, v)
            left[t] = c
        elif keys[t] < k:
            let c = self.ins(right[t], k, v)
            right[t] = c
        else:
            vals[t] = Some(v)
            return t
        self.balance(t)

    /// Sets `k`'s value to `v`, adding `k` when it is absent.
    fn put(mut self, var k: K, var v: V):
        let r = self.ins(root, k, v)
        root = r

    /// The node holding `k`, or -1.
    fn find(self, k: K) -> Int:
        var t = root
        while t >= 0:
            if k < keys[t]: t = left[t]
            elif keys[t] < k: t = right[t]
            else: return t
        -1

    /// The node of the greatest key below `k` (`eq`: or equal to it), or -1.
    fn below(self, k: K, eq: Bool) -> Int:
        var t = root
        var best = -1
        while t >= 0:
            if keys[t] < k or (eq and not (k < keys[t])):
                best = t
                t = right[t]
            else:
                t = left[t]
        best

    /// The node of the least key above `k` (`eq`: or equal to it), or -1.
    fn above(self, k: K, eq: Bool) -> Int:
        var t = root
        var best = -1
        while t >= 0:
            if k < keys[t] or (eq and not (keys[t] < k)):
                best = t
                t = left[t]
            else:
                t = right[t]
        best

    fn cut_min(mut self, t: Int) -> Int:
        if left[t] < 0: return right[t]
        let c = self.cut_min(left[t])
        left[t] = c
        self.balance(t)

    fn cut_max(mut self, t: Int) -> Int:
        if right[t] < 0: return left[t]
        let c = self.cut_max(right[t])
        right[t] = c
        self.balance(t)

    /// Removes the node of the least key, or with `last` the greatest; that node, or -1. Its
    /// key and value stay readable until the next add.
    fn pop_edge(mut self, last: Bool) -> Int:
        let i = self.edge(last)
        if i < 0: return -1
        let r = if last: self.cut_max(root) else: self.cut_min(root)
        root = r
        n -= 1
        free.push(i)
        i

    fn del(mut self, t: Int, k: K) -> Int:
        if t < 0: return t
        if k < keys[t]:
            let c = self.del(left[t], k)
            left[t] = c
        elif keys[t] < k:
            let c = self.del(right[t], k)
            right[t] = c
        else:
            n -= 1
            free.push(t)
            if left[t] < 0: return right[t]
            if right[t] < 0: return left[t]
            var s = right[t]
            while left[s] >= 0: s = left[s]
            let c = self.cut_min(right[t])
            right[s] = c
            left[s] = left[t]
            return self.balance(s)
        self.balance(t)

    /// Removes `k`; whether it was there.
    fn drop(mut self, k: K) -> Bool:
        if self.find(k) < 0: return false
        let r = self.del(root, k)
        root = r
        true

/// An ordered set: its elements in `<` order, each once; `O(log n)` to add, remove and find one
/// (R07.2.4).
///
/// example: `Set([3, 1, 3]).len == 2`
pub struct Set<T>:
    var t: OrdTree<T, ()> = OrdTree()

    /// An empty set; `Set(xs)` builds one from the elements of `xs`.
    ///
    /// cost: \(O(1)\)
    /// example: `Set<Int>().len == 0`
    pub fn new() -> Set<T> = Set(OrdTree<T, ()>())

impl<T> Set<T>:
    @get pub fn len(self) -> Int:
        t.n

    @get pub fn is_empty(self) -> Bool:
        t.n == 0

    /// The least element.
    @get pub fn first(self) -> lends ?T:
        t.key_at(t.edge(false))

    /// The greatest element.
    @get pub fn last(self) -> lends ?T:
        t.key_at(t.edge(true))

    pub fn min(self) -> lends ?T:
        t.key_at(t.edge(false))

    pub fn max(self) -> lends ?T:
        t.key_at(t.edge(true))

    pub fn clear(mut self):
        t.clear()

    /// The elements in order.
    pub fn sorted(self) -> lends List<T>:
        var out: List<T> = []
        for i in t.nodes(): out.push(t.keys[i])
        out

impl<T: Ord> Set<T>:
    // Compare sorted keys without materializing either set or reading freed slots.
    fn compare_keys(self, other: Set<T>) -> Int:
        var stack: List<Int> = []
        other.t.descend(other.t.root, mut stack)
        for i in t.nodes():
            let j = stack.pop() ?? -1
            if j < 0: return 1
            if t.keys[i] != other.t.keys[j]:
                return if t.keys[i] < other.t.keys[j]: -1 else: 1
            other.t.descend(other.t.right[j], mut stack)
        if stack.is_empty: 0 else: -1

    /// Adds `x`; whether it was new.
    pub fn insert(mut self, var x: T) -> Bool:
        if t.find(x) >= 0: return false
        t.put(x, ())
        true

    /// Adds `x`; whether it was new.
    pub fn add(mut self, var x: T) -> Bool:
        self.insert(x)

    /// Removes `x`; whether it was there.
    pub fn remove(mut self, x: T) -> Bool:
        t.drop(x)

    /// Adds `x` when `on`, else removes it.
    pub fn set(mut self, var x: T, on: Bool):
        if on: t.put(x, ()) else: t.drop(x)

    pub fn first_ge(self, x: T) -> lends ?T:
        t.key_at(t.above(x, true))

    pub fn first_gt(self, x: T) -> lends ?T:
        t.key_at(t.above(x, false))

    pub fn last_le(self, x: T) -> lends ?T:
        t.key_at(t.below(x, true))

    pub fn last_lt(self, x: T) -> lends ?T:
        t.key_at(t.below(x, false))

    /// Removes and returns the least element.
    pub fn pop_first(mut self) -> ?T where T: Clone:
        let i = t.pop_edge(false)
        t.key_at(i).clone()

    /// Removes and returns the greatest element.
    pub fn pop_last(mut self) -> ?T where T: Clone:
        let i = t.pop_edge(true)
        t.key_at(i).clone()

/// Equal sets contain the same keys regardless of insertion order.
impl<T: Ord> Eq for Set<T>:
    fn eq(a, b) = a.len == b.len and a.compare_keys(b) == 0

/// Lexicographic order of the sorted keys, a prefix first.
impl<T: Ord> Ord for Set<T>:
    fn lt(a, b) = a.compare_keys(b) < 0

/// `x in s`.
impl<T: Ord> Contains<T> for Set<T>:
    fn contains(self, x: T) -> Bool = t.find(x) >= 0

impl<T> Seq<T> for Set<T>:
    fn iter(self) -> yields lends T:
        for i in t.nodes(): yield t.keys[i]

impl<T> Sized for Set<T>:
    @get fn len(self) -> Int = t.n

/// `Set(s)`: the distinct elements `s` walks, in `<` order. \(O(n \log n)\) (R07.8.1).
///
/// example: `Set([3, 1, 3]).len == 2`
impl<S: Seq<T>, T: Ord + Clone> Into<Set<T>> for S:
    fn into(self) -> Set<T>:
        var out = Set<T>()
        for x in self: out.t.put(x.clone(), ())
        out

/// An ordered map: each key once, in `<` order, with its value; \(O(\log n)\) to read, write
/// and remove one. `m[k]` traps when `k` is absent (`m.get(k)` is the `?V`), `m[k] = v` inserts
/// or replaces, and `m[k] op= v` starts an absent key at `V.default()` (R07.12.9). A map
/// literal `[k: v]` builds one (R01.4.5).
///
/// example: `var by_team = Map<Int, Set<Int>>(); by_team[2].insert(7); 7 in by_team[2]`
@role(map)
pub struct Map<K, V>:
    var t: OrdTree<K, V> = OrdTree()

impl<K, V> Map<K, V>:
    @get pub fn len(self) -> Int = t.n

    @get pub fn is_empty(self) -> Bool = t.n == 0

    /// Make room for at least `cap` keys while preserving the current entries.
    ///
    /// cost: \(O(1)\) if capacity suffices, otherwise \(O(\mathit{cap})\)
    /// example: `var m = Map<Int, Str>(); m[2] = "b"; m.reserve(100); m[2] == "b"`
    pub fn reserve(mut self, cap: Len):
        t.keys.reserve(cap)
        t.vals.reserve(cap)
        t.left.reserve(cap)
        t.right.reserve(cap)
        t.height.reserve(cap)

    fn entry(self, i: Int) -> lends ?Entry<K, V>:
        if i < 0: None else: Entry(key: t.keys[i], val: t.vals[i]!)

    /// The entry of the least key.
    @get pub fn first(self) -> lends ?Entry<K, V> = self.entry(t.edge(false))

    /// The entry of the greatest key.
    @get pub fn last(self) -> lends ?Entry<K, V> = self.entry(t.edge(true))

    pub fn clear(mut self):
        t.clear()

    /// The entries in key order.
    @get pub fn items(self) -> yields lends(self) (K, V):
        for i in t.nodes(): yield (t.keys[i], t.vals[i]!)

    /// The keys in order.
    @get pub fn keys(self) -> yields lends K:
        for i in t.nodes(): yield t.keys[i]

    /// The values in key order.
    @get pub fn values(self) -> yields lends V:
        for i in t.nodes(): yield t.vals[i]!

impl<K: Ord, V> Map<K, V>:
    /// `k`'s value, or `None` when `k` is absent.
    pub fn get(self, k: K) -> lends ?V:
        let i = t.find(k)
        if i < 0: None else: Some(t.vals[i]!)

    /// Removes `k`; its value, or `None` when it was absent.
    pub fn remove(mut self, k: K) -> ?V:
        let i = t.find(k)
        if i < 0: return None
        let v = t.vals[i].take()
        let _ = t.drop(k)
        v

    /// The entry of the least key `>= k`.
    pub fn first_ge(self, k: K) -> lends ?Entry<K, V> = self.entry(t.above(k, true))

    /// The entry of the least key `> k`.
    pub fn first_gt(self, k: K) -> lends ?Entry<K, V> = self.entry(t.above(k, false))

    /// The entry of the greatest key `<= k`.
    pub fn last_le(self, k: K) -> lends ?Entry<K, V> = self.entry(t.below(k, true))

    /// The entry of the greatest key `< k`.
    pub fn last_lt(self, k: K) -> lends ?Entry<K, V> = self.entry(t.below(k, false))

    /// Removes and returns the entry of the least key.
    pub fn pop_first(mut self) -> ?(K, V) where K: Clone:
        let i = t.pop_edge(false)
        if i < 0: None else: Some((t.keys[i].clone(), t.vals[i].take()!))

    /// Removes and returns the entry of the greatest key.
    pub fn pop_last(mut self) -> ?(K, V) where K: Clone:
        let i = t.pop_edge(true)
        if i < 0: None else: Some((t.keys[i].clone(), t.vals[i].take()!))

/// `k in m`: whether `k` has a value.
impl<K: Ord, V> Contains<K> for Map<K, V>:
    fn contains(self, k: K) -> Bool = t.find(k) >= 0

impl<K: Ord, V> IndexGet<K, V> for Map<K, V>:
    fn at(self, k: K) -> lends V uses checks:
        let i = t.find(k)
        check_key(i >= 0)
        t.vals[i]!

impl<K: Ord + Clone, V: Default> IndexMut<K, V> for Map<K, V>:
    fn at(mut self, k: K) -> lends mut V:
        var i = t.find(k)
        if i < 0:
            t.put(k.clone(), V.default())
            i = t.find(k)
        lend mut self.t.vals[i]!

impl<K: Ord + Clone, V> IndexSet<K, V> for Map<K, V>:
    fn set(mut self, k: K, var v: V):
        t.put(k.clone(), v)

/// Materialize key-value pairs in walk order, replacing earlier values at
/// equal keys. \(O(n \log n)\).
///
/// example: `let m: Map<Int, Int> = [(1, 2), (1, 5)].collect(); m[1] == 5`
impl<S: Seq<(K, V)>, K: Ord + Clone, V: Clone> Into<Map<K, V>> for S:
    fn into(self) -> Map<K, V>:
        var out = Map<K, V>()
        for (k, v) in self: out[k] = v.clone()
        out

impl<K, V> Seq<(K, V)> for Map<K, V>:
    fn iter(self) -> yields lends(self) (K, V):
        for i in t.nodes(): yield (t.keys[i], t.vals[i]!)

impl<K, V> Sized for Map<K, V>:
    @get fn len(self) -> Int = t.n

/// A set prints as its elements in order, one space apart, as a list does (R10.3.5).
impl Show for Set<T: Show>:
    fn show(s):
        var out = ""
        for x in s:
            if not out.is_empty: out += " "
            out += "{x}"
        out

/// A map prints as its entries in key order, one `k v` per line, as a list of pairs does
/// (R10.3.5).
impl Show for Map<K: Show, V: Show>:
    fn show(m):
        var out = ""
        for (k, v) in m.items:
            if not out.is_empty: out += "\n"
            out += "{k} {v}"
        out

impl<K: Inspect, V: Inspect> Inspect for Map<K, V>:
    fn inspect(self, mut out: Str, fmt: Fmt):
        out.push('{')
        var first = true
        for (k, v) in self:
            if not first: out.append(", ")
            k.inspect(mut out, fmt)
            out.append(": ")
            v.inspect(mut out, fmt)
            first = false
        out.push('}')

impl<T: Inspect> Inspect for Set<T>:
    fn inspect(self, mut out: Str, fmt: Fmt):
        out.push('{')
        var first = true
        for x in self:
            if not first: out.append(", ")
            x.inspect(mut out, fmt)
            first = false
        out.push('}')
