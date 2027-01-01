// expect: ok, output "ok"
// input: "1 300\n"
// model: Map
// model: Set
// Map<Int, Int> and Set<Int> against a List<?Int> and a List<Bool> indexed by key: seeded random
// m[k] = v, m[k] += v, remove, pop_first, pop_last and clear, with get, contains, len, items,
// first, last and the four neighbour searches compared after each op. Reads `seed n`; prints
// the first op that differs.

/// A Lehmer generator: the case's own, so it needs no `std.rand`.
struct Lcg:
    var x: Int

impl Lcg:
    fn int(mut self, lo: Int, hi: Int) -> Int:
        x = x * 48271 % 2147483647
        lo + x % (hi - lo + 1)

fn key(i: Int) -> Int = 3 * i - 50

/// Match every occupied slot in order, including both ends and gaps.
fn same_items(m: Map<Int, Int>, a: List<?Int>) -> Bool:
    var i = 0
    var seen = 0
    for (k, v) in m.items:
        while i < a.len and a[i] == None: i += 1
        if i == a.len or k != key(i) or v != a[i]!: return false
        i += 1
        seen += 1
    while i < a.len and a[i] == None: i += 1
    i == a.len and seen == m.len

/// The entry of `a` nearest slot `i` stepping by `d`, starting at `i` when `with`.
fn near(a: List<?Int>, i: Int, d: Int, with: Bool) -> ?(Int, Int):
    var j = if with: i else: i + d
    while j >= 0 and j < a.len:
        if let v = a[j]: return Some((key(j), v))
        j += d
    None

fn pair(hit: ?Entry<Int, Int>) -> ?(Int, Int):
    if let e = hit: Some((e.key, e.val)) else: None

fn near_in(b: List<Bool>, i: Int, d: Int, with: Bool) -> ?Int:
    var j = if with: i else: i + d
    while j >= 0 and j < b.len:
        if b[j]: return Some(key(j))
        j += d
    None

let seed0 = read<Int>()
let n = read<Int>()
var rng = Lcg(seed0 % 2147483646 + 1)
var m = Map<Int, Int>()
var s = Set<Int>()
var a: List<?Int> = List.filled(40, None)
var b: List<Bool> = List.filled(40, false)
var bad = ""
var at = 0
for k in 0..n:
    let op = rng.int(0, 7)
    let i = rng.int(0, 39)
    let v = rng.int(-9, 9)
    if op <= 1:
        m[key(i)] = v
        a[i] = Some(v)
        let _ = s.add(key(i))
        b[i] = true
    elif op == 2:
        m[key(i)] += v
        a[i] = Some((a[i] ?? 0) + v)
    elif op == 3:
        if m.remove(key(i)) != a[i]: bad = "remove"
        a[i] = None
        if s.remove(key(i)) != b[i]: bad = "set remove"
        b[i] = false
    elif op == 4:
        let want = near(a, 0, 1, true)
        if m.pop_first() != want: bad = "pop_first"
        if let (x, _) = want: a[(x + 50) / 3] = None
    elif op == 5:
        let want = near(a, 39, -1, true)
        if m.pop_last() != want: bad = "pop_last"
        if let (x, _) = want: a[(x + 50) / 3] = None
        let top = near_in(b, 39, -1, true)
        if s.pop_last() != top: bad = "set pop_last"
        if let x = top: b[(x + 50) / 3] = false
    elif op == 6:
        if rng.int(0, 5) == 0:
            m.clear()
            a = List.filled(40, None)
            s.clear()
            b = List.filled(40, false)
    else:
        let low = near_in(b, 0, 1, true)
        if s.pop_first() != low: bad = "set pop_first"
        if let x = low: b[(x + 50) / 3] = false
    if not same_items(m, a): bad = "items"
    if m.get(key(i)) != a[i] or m.contains(key(i)) != (a[i] != None): bad = "get"
    if pair(m.first) != near(a, 0, 1, true) or pair(m.last) != near(a, 39, -1, true): bad = "ends"
    if pair(m.first_ge(key(i))) != near(a, i, 1, true) or pair(m.first_gt(key(i))) != near(a, i, 1, false): bad = "above"
    if pair(m.last_le(key(i))) != near(a, i, -1, true) or pair(m.last_lt(key(i))) != near(a, i, -1, false): bad = "below"
    if s.contains(key(i)) != b[i] or s.len != b.count(x => x): bad = "set contains"
    if s.first_ge(key(i)) != near_in(b, i, 1, true) or s.last_lt(key(i)) != near_in(b, i, -1, false): bad = "set near"
    if bad != "":
        at = k
        break
if bad == "": print("ok") else: print("op", at, bad)
