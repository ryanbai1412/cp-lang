// Source: Codeforces 2147F (Exchange Queries), https://codeforces.com/contest/2147/problem/F
// limits: 2000 ms, 250 MB
// Problem: two permutations p and s rank n <= 1e5 items; item i trades for item j when
//   p[i] > p[j] or s[i] > s[j]. After each of q <= 1e5 swaps of two entries of p or of s,
//   print how many pairs (i, j) have j reachable from i (i = j counts). Multitest.
// Solution: sort by value. Cut c (values <= c vs > c) is free when no item has one value
//   on each side; free cuts split the items into SCCs, each reaching all lower ones, so
//   the answer is n(n+1)/2 plus sum d(d-1)/2 over gaps d between consecutive free cuts.
//   Item i covers cuts min(p, s) ..< max(p, s): a SegTree with range add keeps the cuts at
//   the minimum cover (always 0, since cuts 0 and n are free) and their gap sum; a swap
//   re-adds the two changed items, O(log n) per query.
// Bounds: n: 2..=100_000; q: 1..=100_000; p, s: 0..=n; t: 1..=2; i, j: 1..=n

@!multitest
let n: 2..=100_000 = read()
let q: 1..=100_000 = read()
domain Item = 1..=n
domain Cut = 0..=n
var p: [Item]Cut = read()
var s: [Item]Cut = read()

struct Low(cover: Int, first: Cut, last: Cut, gaps: Int)

fn merge(a: ?Low, b: ?Low) -> ?Low:
    let a = a ?? return b
    let b = b ?? return a
    if a.cover < b.cover: return a
    if b.cover < a.cover: return b
    Low(a.cover, a.first, b.last, a.gaps + b.gaps + choose2(b.first - a.last))

let act = Action<?Low, Int>(
    id: 0,
    compose: (f, g) => f + g,
    apply: (f, x, _) => if let l = x: Low(l.cover + f, l.first, l.last, l.gaps) else: None,
    over: Monoid(id: None, op: merge),
    commutes: true,
)
var low = SegTree<Cut, ?Low, Int>(Monoid(id: None, op: merge), [Cut] c => Some(Low(0, c, c, 0)), act:)

fn cover(i: Item, d: Int):
    let (lo, hi) = minmax(p[i], s[i])
    low.apply(lo..hi, d)

for i in Item: cover(i, 1)
repeat q:
    let (t, i, j): (1..=2, Item, Item) = read()
    for x in [i, j]: cover(x, -1)
    if t == 1: p.swap(i, j) else: s.swap(i, j)
    for x in [i, j]: cover(x, 1)
    print(choose2(n + 1) + low.all!.gaps)
