// expect: E0606
// has: "`Int` does not implement `Indexed`"
// has: "`directed`'s parameter `edges` is `S`, where `S: Indexed<E, R>`"
// A call's argument that misses a bound its fn states names the parameter that takes it and
// the bound as the fn writes it: a vertex count passed first, as in C++, is told `edges` is
// the indexed list of edges, not only that `Int` lacks `Indexed`.
use std.graph
let g = Graph.directed(3, [(0, 1), (1, 2)])  // <- here
