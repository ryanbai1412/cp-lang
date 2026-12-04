// Source: Universal Cup 5 Stage 2 (Grand Prix of EPS) E (EPS.AC), UCUP contest 4207 problem 20719
// limits: 1000 ms, 512 MB
// Problem: three rankings of n <= 2e5 contestants; a cut after place i is good when two
//   of the rankings hold the same set of contestants in their first i + 1 places. Print
//   1 + the number of good cuts.
// Solution: for each pair of rankings, invert one: the first i + 1 of the other occupy
//   places 0..=i there exactly when the running maximum of their places equals i. O(n)
//   per pair.
//
// A cut after 0-based position `i` (`0 <= i < n - 1`) is good when two of the
// three rankings `rank[z]`, `rank[y]` contain the exact same set of contestants
// in their first `i + 1` places; the answer is `1 + good.count(b => b)`.
//
// Inverting `rank[y]` (`place = rank[y].inverse()`) maps each contestant to
// their 0-based position in `rank[y]`. Because both rankings are bijections on
// `P`, the first `i + 1` elements of `rank[z]` occupy `{0, ..., i}` in `rank[y]`
// iff their maximum position `reach[i] = max_{j <= i} place[rank[z][j]]` equals `i`.
// Bounds: n: 1..=200_000; rank: 1..=n

@!multitest
let n: 1..=200_000 = read()
domain P = 1..=n
let rank: [0..3][0..n]P = read()

var good: [0..n - 1]Bool = false
for (lo, hi) in rank.pairs():
    let place = hi.inverse()
    let reach = scan([0..n - 1] i => Int(place[lo[i]]), max)
    for i in 0..n - 1 if reach.cut(i + 1) == i: good[i] = true
print(1 + good.count(b => b))
