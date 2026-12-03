// expect: ok, output "1\n0\n2"
// rule: 05.11.1
// input: "1 2\n2 3\n1 4\n"
// A fn reads a top-level value that owns a fresh domain: `t`'s preorder `Pre`, which
// `Rooted` makes, is `Ordered` in the fn's body as at the top level.
let n = 4
domain V = 1..=n
let t = Rooted(Graph.undirected(read<[n - 1](u: V, v: V)>()), V.first!)
fn anc(a: V, b: V) -> Int = if t.is_anc(a, b): 1 else: 0
print(anc(V(2), V(3)))
print(anc(V(3), V(2)))
print(t.size(V(2)))
