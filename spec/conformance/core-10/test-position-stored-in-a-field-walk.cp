// expect: E0805
// rule: 10.1.1
// input: "1\n3\n"
// A case whose first use of a name above `@!multitest` is inside a concrete `fields(x)` walk
// still has that use found, so storing a position of the case's domain there is the error.
struct P(a: Int, b: Int)
var keep = []
@!multitest
let n: 1..=5 = read()
domain V = 0..n
for f in fields(P(1, 2)):
    keep.push(V(0)) // <- here
print(keep.len)
