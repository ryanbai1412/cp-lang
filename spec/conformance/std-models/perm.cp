// expect: ok, output "ok"
// input: "1 300\n"
// model: Perm
// Permutations against brute force: `Perm.new` and `read` take an array exactly when no value
// repeats, `inverse` undoes each step, and `cycles` finds the cycles walking `p` from each unseen
// value finds. Reads `seed n`.
use std.rand.{Rng}
let seed0 = read<Int>()
let n = read<Int>()
domain V = 0..6
fn distinct(xs: List<Int>) -> Bool = (0..6).all(i => (0..6).all(j => i == j or xs[i] != xs[j]))
fn cycles(xs: List<Int>) -> Int:
    var seen = [false for _ in 0..6]
    var c = 0
    for v in 0..6:
        if not seen[v]:
            c += 1
            var at = v
            while not seen[at]:
                seen[at] = true
                at = xs[at]
    c
var rng = Rng(seed0)
var bad = ""
for k in 0..n:
    let pp = rng.perm<V>()
    let xs = if rng.chance(0.5): [pp[V(i)].ord for i in 0..6] else: [rng.int(0, 5) for _ in 0..6]
    let text = " ".join(xs.map(x => "{x}"))
    let r: ?Perm<V> = read(from: text)
    if (r != None) != distinct(xs): bad = "read {text}"
    if let Some(p) = r:
        let q = p.inverse()
        for v in V:
            if p[v].ord != xs[v.ord] or q[p[v]] != v: bad = "index/inverse {text}"
        if p.cycles().len != cycles(xs): bad = "cycles {text}"
        if Perm.new([V] v => V(xs[v.ord])).inverse() != q: bad = "new {text}"
print(if bad == "": "ok" else: bad)
