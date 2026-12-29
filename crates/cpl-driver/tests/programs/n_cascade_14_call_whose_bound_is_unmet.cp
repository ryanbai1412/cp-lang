// expect: E0606
// rule: diagnostics
// lacks: "borrows what it uses"
// A call whose bound is unmet is refused where it was said: the std defaults it would have
// filled are not checked against type parameters it never fixed.
domain V = 0..2
let t = Rooted(Graph.undirected([(V(0), V(1))]), V(0)) // <- here
for v in t.postorder: print(v)
