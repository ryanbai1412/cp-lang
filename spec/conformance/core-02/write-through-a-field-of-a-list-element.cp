// expect: ok, output "1 9 2 7 3 11 8"
// rule: 02.6.1 12.4.6
// A write through a field of a list's element, at any depth and by any write (a mut method,
// `=`, `op=`), is in the element the list lends, not a copy.
struct N:
    var cnt: Int
    var kid: [0..2]?Int
    var xs: List<Int>
    var o: ?Int
struct G:
    var ns: List<N>
var ns: List<N> = [N(0, [None, None], [], None)]
ns[0].xs.push(4)
ns[0].o = 9
ns[0].kid[0] = 2
var g = G(ns.clone())
g.ns[0].kid[1] = 7
g.ns[0].cnt += 3
var gs: List<G> = [g.clone()]
gs[0].ns[0].cnt = 11
gs[0].ns[0].kid[0] = 8
let a = if let c = ns[0].kid[0]: c else: -1
let b = if let c = g.ns[0].kid[1]: c else: -1
let d = if let c = gs[0].ns[0].kid[0]: c else: -1
print(ns[0].xs.len, ns[0].o ?? -1, a, b, g.ns[0].cnt, gs[0].ns[0].cnt, d)
