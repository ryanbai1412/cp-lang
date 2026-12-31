// expect: E0304
// has: "`dist` is a field of type `List<Int>`, not a method, so it can't be called"
// has: "index it: `r.dist[1]`"
// A field called with arguments names its type, and an indexed one says how to read it.
struct R:
    dist: List<Int>
let r = R(dist: [0, 1, 2])
print(r.dist(1))  // <- here
