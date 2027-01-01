//! `List<T>`, `[D]T` and `Str`: values in a run of cells, read and written in \(O(1)\) at a key.
//! Core re-exports all three, so no module imports them.
//!
//! start: `List`, `Str`, `Array`, `List.insert`, `List.remove`
//! example: `var xs = [3, 1]; xs.push(2); xs[2] == 2 and xs.len == 3`
use std.literal.{ListLiteral, Filled}
use std.ops.Unwrap
use std.ranges.range_of
use std.raw.{raw_empty, raw_new, raw_get, raw_set, raw_take, raw_cap, check_key, check_range}
use std.seq.{Seq, IndexGet, IndexMut, IndexedMut, Keyed, Positional, Indexed, Slice, Window}

fn out(text: Raw<Char>, n: Int) = @intrinsic("out")
fn err_out(text: Raw<Char>, n: Int) = @intrinsic("err_out")
fn fail_with(text: Raw<Char>, n: Int) = @intrinsic("fail")

/// A growable run of `T`s, `[a, b]`: \(O(1)\) at a position and amortized \(O(1)\) to `push` (R07.1).
///
/// example: `[2, 5][1] == 5`
@role(list)
pub struct List<T>:
    var buf: Raw<T>
    /// The keys `lo..hi`: positions in `buf`. An owned list has `lo == 0`; a view of another
    /// list shares its `buf` and keeps its keys (R07.4.17, ownership.md 3c).
    var lo: Int
    var hi: Int
    var cap: Int

    /// An empty list of elements of type `T`.
    ///
    /// cost: \(O(1)\)
    /// example: `List<Int>.new().is_empty`
    pub fn new() -> List<T>:
        List(raw_empty(), 0, 0, 0)

    /// A list of `n` copies of `x`.
    ///
    /// cost: \(O(n)\)
    /// example: `List<Int>.filled(3, 7) == [7, 7, 7]`
    pub fn filled(n: Int, x: T) -> List<T>:
        List(raw_new(n, x), 0, n, n)

    /// The number of elements.
    ///
    /// cost: \(O(1)\)
    /// example: `[3, 5].len == 2`
    @get pub fn len(self) -> Int:
        hi - lo

    /// Borrows the element at key `i`.
    ///
    /// cost: \(O(1)\)
    /// example: `[3, 5].get(1) == 5`
    pub fn get(self, i: Int) -> lends T uses checks:
        check_key(lo <= i and i < hi)
        buf[i]

    /// Yields the elements in order, borrowing each one.
    ///
    /// cost: \(O(n)\) for a full walk
    /// example: `[x + 1 for x in [2, 4].each()] == [3, 5]`
    pub fn each(self) -> yields lends T:
        for i in lo..hi: yield raw_get(buf, i)

    /// Room for `k` elements without another move of the ones held.
    ///
    /// cost: \(O(n)\)
    /// example: `var xs = [4, 2]; xs.reserve(8); xs == [4, 2]`
    pub fn reserve(mut self, k: Int):
        if k > cap:
            var nb = raw_cap(k)
            for i in 0..hi: raw_set(mut nb, i, raw_take(mut buf, i))
            buf = nb
            cap = k

    /// Appends `x` and returns its index, the old length. Earlier indices stay valid as the list grows.
    ///
    /// cost: amortized \(O(1)\)
    /// example: `var xs = [4, 2]; let i = xs.push_id(7); i == 2 and xs[i] == 7`
    pub fn push_id(mut self, var x: T) -> Int:
        let i = self.len
        self.push(x)
        i

    /// Exchanges the elements at positions `i` and `j`.
    ///
    /// cost: \(O(1)\)
    /// example: `var xs = [4, 2]; xs.swap(0, 1); xs == [2, 4]`
    pub fn swap(mut self, i: Int, j: Int) uses checks:
        check_key(0 <= i and i < hi and 0 <= j and j < hi)
        if i != j:
            let x = raw_take(mut buf, i)
            raw_set(mut buf, i, raw_take(mut buf, j))
            raw_set(mut buf, j, x)

    /// `x` at position `i`, the elements from `i` on one later.
    ///
    /// cost: \(O(n)\)
    /// example: `var xs = [2, 4]; xs.insert(1, 3); xs == [2, 3, 4]`
    pub fn insert(mut self, i: Int, var x: T):
        assert 0 <= i and i <= hi, "insert: a position past the end"
        self.push(x)
        if i == hi - 1: return
        // Move each element once into the gap left by the previous take.
        var k = hi - 1
        let added = raw_take(mut buf, k)
        while k > i:
            raw_set(mut buf, k, raw_take(mut buf, k - 1))
            k -= 1
        raw_set(mut buf, i, added)

    /// The element at `i`, the ones after it one earlier.
    ///
    /// cost: \(O(n)\)
    /// example: `var xs = [2, 3, 4]; let y = xs.remove(1); y == 3 and xs == [2, 4]`
    @aka(pop, args: 1)
    pub fn remove(mut self, i: Int) -> T uses checks:
        check_key(0 <= i and i < hi)
        let x = raw_take(mut buf, i)
        for k in i + 1..hi: raw_set(mut buf, k - 1, raw_take(mut buf, k))
        hi -= 1
        x

    /// The element at `i`, moved out, with `x` left in its place.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var xs = ["a", "b"]; xs.replace(0, "c") == "a" and xs == ["c", "b"]`
    pub fn replace(mut self, i: Int, var x: T) -> T uses checks:
        check_key(0 <= i and i < hi)
        let old = raw_take(mut buf, i)
        raw_set(mut buf, i, x)
        old

    /// Append an owned list by moving its elements, or copy the elements of a slice.
    ///
    /// cost: amortized \(O(m)\) for \(m\) added elements plus any slice element clones
    /// example: `var xs = [1]; xs.extend([2, 3]); xs.extend([3, 4, 5][1..]); xs == [1, 2, 3, 4, 5]`
    pub fn extend<S: ListBatch<T>>(mut self, var xs: S):
        xs.append_to(mut self)

    /// Whether the list has no elements.
    ///
    /// cost: \(O(1)\)
    /// example: `not [1].is_empty`
    @get pub fn is_empty(self) -> Bool:
        hi == lo

    /// Removes and returns the last element, or returns `None` for an empty list.
    ///
    /// cost: \(O(1)\)
    /// example: `var xs = [3]; let last = xs.pop(); last == Some(3) and xs.pop() == None`
    pub fn pop(mut self) -> ?T:
        if hi == 0: return None
        hi -= 1
        Some(raw_take(mut buf, hi))

    /// The list, moved out, with `[]` left in its place (R05.2): `xs[i].take()` moves an element
    /// out of a place that stays alive.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var xs = [1, 2]; let ys = xs.take(); xs.len == 0 and ys == [1, 2]`
    pub fn take(mut self) -> List<T>:
        var out = List<T>.new()
        swap(mut out, mut self)
        out

    /// Every element in order, moved out, with `[]` left in its place (R05.6.5): the items it
    /// yields are owned, so a loop over it keeps them with no `.clone()`.
    ///
    /// cost: \(O(n)\)
    /// traps: never
    /// example: `var xs = [1, 2]; let ys = [x for x in xs.drain()]; xs.len == 0 and ys == [1, 2]`
    pub fn drain(mut self) -> yields T:
        var out = self.take()
        for i in out.lo..out.hi: yield raw_take(mut out.buf, i)

    /// Keeps at most the first `k` elements.
    ///
    /// cost: \(O(1)\)
    /// example: `var xs = [3, 4, 5]; xs.truncate(2); xs == [3, 4]`
    pub fn truncate(mut self, k: Int) uses checks:
        check_key(0 <= k)
        if k < hi: hi = k

    /// Empties the list and keeps its capacity.
    ///
    /// cost: \(O(1)\)
    /// example: `var xs = [3, 4]; xs.clear(); xs.is_empty`
    pub fn clear(mut self):
        hi = 0

    /// `k` elements: the first ones kept, any new ones `x` (seq/U58).
    ///
    /// cost: \(O(n + k)\) for constant-time clones
    /// example: `var xs = [3]; xs.resize(3, 5); xs == [3, 5, 5]`
    pub fn resize(mut self, k: Int, x: T) uses checks where T: Clone:
        check_key(0 <= k)
        if k > cap: self.reserve(if k > 2 * cap: k else: 2 * cap)
        while hi < k:
            raw_set(mut buf, hi, x.clone())
            hi += 1
        self.truncate(k)

    /// Every element `x` (seq/U58).
    ///
    /// cost: \(O(n)\) for constant-time clones
    /// example: `var xs = [1, 2]; xs.fill(7); xs == [7, 7]`
    pub fn fill(mut self, x: T) where T: Clone:
        for i in 0..hi:
            raw_take(mut buf, i)
            raw_set(mut buf, i, x.clone())

    /// An array's storage as a list: the same buffer and keys, lent, and no room to grow
    /// (R02.8.2).
    fn of_array<D: Domain>(a: Array<D, T>) -> lends List<T> = List(a.buf, 0, a.hi - a.lo, 0)

    fn from_array<D: Domain>(var a: Array<D, T>) -> List<T>:
        let n = a.hi - a.lo
        List(a.buf, 0, n, n)

    /// Its positions `l..r`, lent: the same buffer and keys, and no room to grow (R07.4.17).
    fn window_of(self, l: Int, r: Int) -> lends List<T> =
        List(buf, lo + l, lo + r, 0)

@role(batch_source)
trait ListBatch<T>:
    fn append_to(var self, mut dst: List<T>)

impl<T> ListBatch<T> for List<T>:
    fn append_to(var self, mut dst: List<T>):
        // Reserve once for the transfer, doubling for small increments as push does.
        let end = dst.hi + (hi - lo)
        if end > dst.cap: dst.reserve(if end > 2 * dst.cap: end else: 2 * dst.cap)
        for i in lo..hi:
            raw_set(mut dst.buf, dst.hi, raw_take(mut buf, i))
            dst.hi += 1

impl<S: Indexed<D, T>, D: Domain, T: Clone> ListBatch<T> for Slice<S>:
    fn append_to(var self, mut dst: List<T>):
        for x in self: dst.push(x.clone())

impl<T> Window for List<T>:
    fn window(self, lo: Int, hi: Int) -> lends List<T> = self.window_of(lo, hi)
    @get fn end(self) -> Int = self.hi

/// `[D]T`: one `T` for each position of the domain `D`, read and written at a `D` (R04.3).
///
/// example: `domain V = 1..=2; let a: [V]Int = [4, 6]; a[1] == 4`
@role(array)
pub struct Array<D: Domain, T>:
    buf: Raw<T>
    /// Key ordinals lo..hi. Storage is always dense, starting at slot zero.
    lo: Int
    hi: Int

    /// The number of cells in the array.
    ///
    /// cost: \(O(1)\)
    /// example: `domain V = 1..=3; let a: [V]Int = 0; a.len == 3`
    @get pub fn len(self) -> Int:
        hi - lo

    /// Whether the array has no cells.
    ///
    /// cost: \(O(1)\)
    /// example: `domain V = 0..0; let a: [V]Int = 0; a.is_empty`
    @get pub fn is_empty(self) -> Bool = hi == lo

    /// The cells at offsets `lo..hi`, lent with their original keys.
    ///
    /// cost: \(O(1)\)
    /// traps: unless `0 <= lo <= hi <= self.len`
    /// example: `domain D = 0..3; let a: [D]Int = [1, 2, 3]; a.window(1, 3).len == 2`
    pub fn window(self, lo: Int, hi: Int) -> lends Slice<Array<D, T>> uses checks:
        check_key(0 <= lo and lo <= hi and hi <= self.len)
        Slice(self, lo, hi)

    /// The ordinal just past the last key.
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `domain D = 0..3; let a: [D]Int = [1, 2, 3]; a.end == 3`
    @get pub fn end(self) -> Int = self.hi

    /// An array with `x` at every position of `D`.
    ///
    /// cost: \(O(n)\)
    /// example: `domain V = 1..=2; let a = Array<V, Int>.filled(5); a[1] == 5 and a[2] == 5`
    pub fn filled(x: T) -> Array<D, T>:
        Array(raw_new(D.count, x), 0, D.count)

    /// Borrows the cell at position `i`.
    ///
    /// cost: \(O(1)\)
    /// example: `domain V = 1..=2; let a: [V]Int = [4, 6]; a.get(V(2)) == 6`
    pub fn get(self, i: D) -> lends T uses checks:
        check_key(lo <= i.ord and i.ord < hi)
        buf[i.ord - lo]

    /// `a.swap(i, j)`: the elements at keys `i` and `j` trade places (R07.3.6). \(O(1)\)
    ///
    /// cost: \(O(1)\)
    /// example: `domain V = 1..=2; var a: [V]Int = [4, 6]; a.swap(V(1), V(2)); a[1] == 6 and a[2] == 4`
    pub fn swap(mut self, i: D, j: D) uses checks:
        check_key(lo <= i.ord and i.ord < hi and lo <= j.ord and j.ord < hi)
        if i.ord != j.ord:
            let x = raw_take(mut buf, i.ord - lo)
            raw_set(mut buf, i.ord - lo, raw_take(mut buf, j.ord - lo))
            raw_set(mut buf, j.ord - lo, x)

    /// Borrows each cell in domain order.
    ///
    /// cost: \(O(n)\) for a full walk
    /// example: `domain V = 1..=2; let a: [V]Int = [4, 6]; [x for x in a.each()] == [4, 6]`
    pub fn each(self) -> yields lends T:
        for i in lo..hi: yield raw_get(buf, i - lo)

/// Cell by cell, in walk order (R08.1.6).
impl<D: Domain, T: Eq> Eq for Array<D, T>:
    fn eq(a, b):
        if a.len != b.len: return false
        for i in 0..a.len:
            if raw_get(a.buf, i) != raw_get(b.buf, i): return false
        true

/// Cell by cell in walk order, a prefix first, as a list (R08.1.5), so a table keys a `Map`.
impl<D: Domain, T: Ord> Ord for Array<D, T>:
    fn lt(a, b):
        let n = if a.len < b.len: a.len else: b.len
        for i in 0..n:
            let (x, y) = (raw_get(a.buf, i), raw_get(b.buf, i))
            if x != y: return x < y
        a.len < b.len

/// Every cell present, in one pass: a `[D]T`, or a trap R0301 at the first gap (R02.4.8).
impl<D: Domain, T> Unwrap<Array<D, T>> for Array<D, ?T>:
    fn unwrap(self) -> lends Array<D, T>:
        var out: Raw<T> = raw_cap(hi - lo)
        for i in 0..(hi - lo): raw_set(mut out, i, raw_get(buf, i)!)
        Array(out, lo, hi)

/// Every element present, in one pass: a `List<T>`, or a trap R0301 at the first gap (R02.4.8).
impl<T> Unwrap<List<T>> for List<?T>:
    fn unwrap(self) -> lends List<T>:
        var out: List<T> = []
        for x in self: out.push(x!)
        out

/// Takes ownership of exactly `n` initialized cells. As with `raw_get`, the caller
/// must supply the correct buffer length and fill every cell before this call.
///
/// cost: \(O(1)\), the list takes the buffer
/// example: `use std.list.{raw_list}; use std.raw.{raw_new}; raw_list(raw_new(2, 7), 2) == [7, 7]`
pub fn raw_list<T>(var buf: Raw<T>, n: Int) -> List<T>:
    var xs = List<T>()
    xs.buf = buf
    xs.hi = n
    xs.cap = n
    xs

/// A whole list supplies one element per position in walk order (R04.8.10).
@coerce
fn array_of_list<D: Domain, T>(var xs: List<T>) -> [D]T:
    check_range(xs.lo == 0 and D.fills(xs.hi))
    Array(xs.buf, xs.lo, xs.hi)

/// A list read where a read-only `[D]T` is: a view of its buffer, which it lends (R05.3.1).
@coerce
fn array_view_of_list<D: Domain, T>(xs: List<T>) -> lends [D]T:
    check_range(xs.lo == 0 and D.fills(xs.hi))
    Array(xs.buf, xs.lo, xs.hi)

/// A counted array where a `List<T>` is read: the same storage and keys `0..n`, lent, with no
/// room to grow (R02.8.2).
@coerce
fn list_view_of_array<D: Domain, T>(a: Array<D, T>) -> lends List<T> = List<T>.of_array(a)

/// A counted array where a `List<T>` is kept: the list takes its storage, keyed `0..n`.
@coerce
fn list_of_array<D: Domain, T>(var a: Array<D, T>) -> List<T> = List<T>.from_array(a)

/// A word: a flat sequence of `Char`s, `"ab"` (R02.3).
///
/// example: `"abc"[1] == 'b'`
@role(str)
pub struct Str:
    pub var chars: List<Char>

    /// The empty string; `Str(x)` is `x`'s conversion to a word (R07.8.1).
    ///
    /// cost: \(O(1)\)
    /// example: `Str.new() == ""`
    pub fn new() -> Str = Str(List<Char>.new())

    /// The number of characters.
    ///
    /// cost: \(O(1)\)
    /// example: `"abc".len == 3`
    @get pub fn len(self) -> Int:
        chars.len

    /// Whether the string has no characters.
    ///
    /// cost: \(O(1)\)
    /// example: `"".is_empty`
    @get pub fn is_empty(self) -> Bool:
        chars.is_empty

    /// The character at key `i`.
    ///
    /// cost: \(O(1)\)
    /// example: `"abc".get(2) == 'c'`
    pub fn get(self, i: Int) -> Char uses checks:
        chars.get(i)

    /// Yields the characters in order.
    ///
    /// cost: \(O(n)\) for a full walk
    /// example: `[c for c in "ab".each()] == ['a', 'b']`
    pub fn each(self) -> yields lends Char:
        for c in chars: yield c

    /// Adds character `c` at the end.
    ///
    /// cost: amortized \(O(1)\)
    /// example: `var s = "ab"; s.push('c'); s == "abc"`
    pub fn push(mut self, c: Char):
        chars.push(c)

    /// Writes the text to standard output as it is.
    ///
    /// cost: \(O(n)\)
    /// example: `let s = "ok"; s.write_out(); s == "ok"`
    pub fn write_out(self):
        if chars.lo == 0: out(chars.buf, chars.hi)
        else:
            var copy = Str.new()
            copy.chars.reserve(chars.len)
            copy.append(self)
            out(copy.chars.buf, copy.chars.hi)

    /// Writes the string apart from the program's output, as `debug` does (Rtrace.4).
    ///
    /// cost: \(O(n)\)
    /// example: `let s = "trace"; s.write_err(); s.len == 5`
    pub fn write_err(self):
        if chars.lo == 0: err_out(chars.buf, chars.hi)
        else: Str(chars.clone()).write_err()

    /// Adds the characters of `s` at the end in order.
    ///
    /// cost: amortized \(O(m)\) for \(m\) added elements
    /// example: `var s = "ab"; s.append("cd"); s == "abcd"`
    pub fn append(mut self, s: Str):
        for i in s.chars.lo..s.chars.hi: chars.push(raw_get(s.chars.buf, i))

    /// The string, moved out, with `""` left in its place (R05.2).
    ///
    /// cost: \(O(1)\)
    /// traps: never
    /// example: `var s = "ab"; let t = s.take(); s.len == 0 and t == "ab"`
    pub fn take(mut self) -> Str = Str(chars.take())

impl Window for Str:
    // Not `Str(..)`: that is the conversion (R02.6.3, R07.8.1), a copy keyed from 0.
    fn window(self, lo: Int, hi: Int) -> lends Str:
        var s = Str()
        s.chars = self.chars.window_of(lo, hi)
        s
    @get fn end(self) -> Int = self.chars.hi

// A literal supplies exactly n characters. Take its buffer as a full list.
@role(str_literal)
fn str_of(var text: Raw<Char>, n: Int) -> Str:
    var s = Str()
    s.chars.buf = text
    s.chars.hi = n
    s.chars.cap = n
    s

// `assert c, "..{x}.."` that fails: R0401 with the message its holes build (R09.3.7).
@role(fail)
fn assert_failed(message: Str):
    let chars = message.chars
    if chars.lo == 0: fail_with(chars.buf, chars.hi)
    else:
        // Cloning the slice rebases it at zero. Recursing here would put
        // every caller of a formatted assertion on a recursive stack path.
        let copy = chars.clone()
        fail_with(copy.buf, copy.hi)

// `Str of "01"`, `Str(len: ..)`: `s.len`, or -1 when one of `s`'s characters is not one of the
// alphabet's `n`; a negative `n` allows any (R02.3.2).
@role(alphabet)
fn spelled_len(s: Str, alphabet: Raw<Char>, n: Int) -> Int:
    if n >= 0:
        for c in s:
            var hit = false
            for i in 0..n:
                if raw_get(alphabet, i) == c: hit = true
            if not hit: return -1
    s.len

/// `s + t`: a new string, `s`'s characters then `t`'s (R02.3.3).
impl Add for Str:
    fn add(self, other: Str) -> Str = str_concat(self, other)

/// `s + c`: a new string ending in the character `c` (R02.3.3).
impl Add<Char> for Str:
    fn add(self, c: Char) -> Str:
        var out = Str()
        out.chars.reserve(self.len + 1)
        out.append(self)
        out.push(c)
        out

/// `xs + s`: a new list, `xs`'s elements then the ones `s` walks, of a list, a view or any other
/// sequence (R02.3.3, R04a.2.3). \(O(|xs| + |s|)\).
impl<T: Clone, S: Seq<T>> Add<S> for List<T>:
    fn add(self, var other: S) -> List<T>:
        var out = List<T>()
        for x in self: out.push(x.clone())
        for x in other: out.push(x.clone())
        out

/// `[x] * n`: a new list of `xs`'s elements `n` times over, each a copy of its own; a negative
/// `n` gives `[]` (R01.11.1). \(O(|xs| n)\).
impl<T: Clone> Mul<Int> for List<T>:
    fn mul(self, n: Int) -> List<T>:
        var out = List<T>()
        for _ in 0..n:
            for x in self: out.push(x.clone())
        out

// One buffer of the joint length, filled by position: no growth, no walk.
fn str_concat(a: Str, b: Str) -> Str:
    let (m, n) = (a.len, a.len + b.len)
    var out = Str()
    out.chars.reserve(n)
    for i in 0..m: raw_set(mut out.chars.buf, i, raw_get(a.chars.buf, a.chars.lo + i))
    for i in m..n: raw_set(mut out.chars.buf, i, raw_get(b.chars.buf, b.chars.lo + i - m))
    out.chars.hi = n
    out

/// Strings compare character by character, a prefix first (R08.1.5).
impl Eq for Str:
    fn eq(a, b) = str_eq(a, b)
impl Ord for Str:
    fn lt(a, b):
        let n = if a.len < b.len: a.len else: b.len
        for i in 0..n:
            let x = a.get(a.chars.lo + i)
            let y = b.get(b.chars.lo + i)
            if x != y: return x < y
        a.len < b.len

// By position, not key: a window keeps its source's keys (`Window for Str`).
fn str_eq(a: Str, b: Str) -> Bool:
    if a.len != b.len: return false
    for i in 0..a.len:
        if a.get(a.chars.lo + i) != b.get(b.chars.lo + i): return false
    true

/// The same length and equal values in order.
impl<T: Eq> Eq for List<T>:
    fn eq(a, b):
        if a.len != b.len: return false
        for i in 0..a.len:
            if raw_get(a.buf, a.lo + i) != raw_get(b.buf, b.lo + i): return false
        true
/// Lists compare element by element, a prefix first (R08.1.5).
impl<T: Ord> Ord for List<T>:
    fn lt(a, b):
        let n = if a.len < b.len: a.len else: b.len
        for i in 0..n:
            let (x, y) = (raw_get(a.buf, a.lo + i), raw_get(b.buf, b.lo + i))
            if x != y: return x < y
        a.len < b.len

/// A new buffer holding a clone of each element.
impl<T: Clone> Clone for List<T>:
    fn clone(a):
        // A fill would first duplicate the first element across the whole
        // buffer, quadratic when just that element holds a long list.
        let n = a.hi - a.lo
        var buf = raw_cap(n)
        for i in 0..n: raw_set(mut buf, i, raw_get(a.buf, a.lo + i).clone())
        var out = List<T>()
        out.buf = buf
        out.hi = n
        out.cap = n
        out
impl Clone for Str:
    // Not `Str(a.chars)`: that is the conversion (R02.6.3, R07.8.1), a char-by-char rebuild.
    fn clone(a):
        var s = Str()
        s.chars = a.chars.clone()
        s
impl<D: Domain, T: Clone> Clone for Array<D, T>:
    /// A new buffer at the same keys.
    fn clone(a):
        var buf = raw_cap(a.hi - a.lo)
        for i in 0..(a.hi - a.lo): raw_set(mut buf, i, raw_get(a.buf, i).clone())
        Array(buf, a.lo, a.hi)

/// `[D]T` reads `D.count` values, in walk order (R10.2.1).
impl<D: Domain, T: Read> Read for Array<D, T>:
    fn read(mut input: Input) -> [D]T:
        let n = D.count
        var buf: Raw<T> = raw_cap(n)
        for i in 0..n: raw_set(mut buf, i, input.read<T>())
        Array(buf, 0, n)

impl<T> ListLiteral<T> for List<T>:
    fn with_room(k: Int) -> List<T>:
        var xs = List.new()
        xs.reserve(k)
        xs

    fn push(mut self, var x: T):
        if hi == cap: self.reserve(if cap == 0: 4 else: cap * 2)
        raw_set(mut buf, hi, x)
        hi += 1

impl<D: Domain, T> Filled<T> for Array<D, T>:
    fn filled(x: T) -> Array<D, T>:
        [D].filled(x)

/// A list, a string and an array read in O(1) at any key, by position from 0 or, for an
/// array, by its domain's positions (R12.4.5).
impl<T> Positional<T> for List<T>:
    fn nth(self, k: Int) -> lends T uses checks = self.get(self.lo + k)
impl<T> IndexGet<Int, T> for List<T>:
    fn at(self, i: Int) -> lends T uses checks = self.get(i)
impl<T> Indexed<Int, T> for List<T>:
    @get fn keys(self) -> Range<Int> = self.lo..self.hi
impl Positional<Char> for Str:
    fn nth(self, k: Int) -> Char uses checks = self.get(self.chars.lo + k)
impl IndexGet<Int, Char> for Str:
    fn at(self, i: Int) -> Char uses checks = self.get(i)
impl Indexed<Int, Char> for Str:
    @get fn keys(self) -> Range<Int> = self.chars.lo..self.chars.hi
impl<T> IndexMut<Int, T> for List<T>:
    fn at(mut self, i: Int) -> lends mut T uses checks:
        check_key(0 <= i and i < self.hi)
        lend mut self.buf[i]
impl<T> IndexedMut<Int, T> for List<T>
impl IndexMut<Int, Char> for Str:
    fn at(mut self, i: Int) -> lends mut Char uses checks:
        check_key(0 <= i and i < self.chars.hi)
        lend mut self.chars.buf[i]
impl IndexedMut<Int, Char> for Str
impl<D: Domain, T> Keyed<D, T> for Array<D, T>:
    fn items(self) -> yields lends(self) (D, T):
        for i in self.lo..self.hi: yield (D.nth(i), raw_get(self.buf, i - self.lo))
impl<D: Domain, T> Positional<T> for Array<D, T>:
    fn nth(self, k: Int) -> lends T uses checks = self.get(D.nth(self.lo + k))
impl<D: Domain, T> IndexGet<D, T> for Array<D, T>:
    fn at(self, i: D) -> lends T uses checks = self.get(i)
impl<D: Domain, T> Indexed<D, T> for Array<D, T>:
    @get fn keys(self) -> Range<D> = range_of(self.lo, self.hi, 1)
impl<D: Domain, T> IndexMut<D, T> for Array<D, T>:
    fn at(mut self, i: D) -> lends mut T uses checks:
        check_key(self.lo <= i.ord and i.ord < self.hi)
        lend mut self.buf[i.ord - self.lo]
impl<D: Domain, T> IndexedMut<D, T> for Array<D, T>

/// `Str(s)`: a new word of the characters `s` walks, in walk order. \(O(n)\) (R07.8.1).
impl<S: Seq<Char>> Into<Str> for S:
    fn into(self) -> Str:
        var out = Str()
        for c in self: out.push(c)
        out

/// `Str(c)`: the one-character word `c`; a `Char` is one character of text (R07.8.1).
impl Into<Str> for Char:
    fn into(self) -> Str:
        var out = Str()
        out.push(self)
        out

/// `List(s)`: a new list of `s`'s elements in walk order. \(O(n)\) (R07.8.1).
impl<S: Seq<T>, T> Into<List<T>> for S:
    fn into(self) -> lends List<T>:
        var xs = List<T>()
        for x in self: xs.push(x)
        xs

/// \(O(n)\). The same cells keyed by `keys`, which must have the same length (traps otherwise):
/// a table computed on offsets handed back in the caller's keys, `z.rekey(s.keys)`.
///
/// cost: \(O(n)\), allocates
/// empty: `let a: List<Int> = []; a.rekey(5..5).len == 0`
/// traps: for a length mismatch, gaps in the keys or incomplete coverage of a finite domain
/// order: same cells, keyed by `keys`
/// example: `[4, 5].rekey(10..12)[11] == 5`
@lint(
    query_index_shift,
    from: "let i: 1..=n = read()",
    advice: "domain I = 1..=n",
    holes: "n",
    also: "self[i - 1]",
)
@lint(
    query_index_shift,
    from: "let (i, j): (1..=n, T) = read()",
    advice: "domain I = 1..=n",
    holes: "n, T",
    also: "self[i - 1]",
)
@lint(
    query_index_shift,
    from: "let (j, i): (T, 1..=n) = read()",
    advice: "domain I = 1..=n",
    holes: "n, T",
    also: "self[i - 1]",
)
@lint(
    query_index_shift,
    from: "let (i, j, k): (1..=n, T, U) = read()",
    advice: "domain I = 1..=n",
    holes: "n, T, U",
    also: "self[i - 1]",
)
@lint(
    query_index_shift,
    from: "let (j, i, k): (T, 1..=n, U) = read()",
    advice: "domain I = 1..=n",
    holes: "n, T, U",
    also: "self[i - 1]",
)
@lint(
    query_index_shift,
    from: "let (j, k, i): (T, U, 1..=n) = read()",
    advice: "domain I = 1..=n",
    holes: "n, T, U",
    also: "self[i - 1]",
)
pub fn rekey<D: Domain, K: Domain, T: Clone>(self: Indexed<D, T>, keys: Range<K>) -> [K]T:
    check_range(self.len == keys.len)
    let at = keys.start.ord
    check_range(keys.contiguous and K.covers(at, self.len))
    var out: Raw<T> = raw_cap(self.len)
    for i in 0..self.len: raw_set(mut out, i, self.nth(i).clone())
    Array(out, at, at + self.len)
