// expect: ok, output "2\n3\n1"
// rule: R05.5
// A struct field takes the path `a.xs`: `a`'s other fields stay readable, and refilling
// `a.xs` makes `a` whole again.
struct Box:
    xs: List<Int>
struct Pair:
    var xs: List<Int>
    n: Int
var a = Pair([1, 2], 3)
let b = Box(a.xs)
print(b.xs.len)
print(a.n)
a.xs = [7]
let c = a
print(c.xs.len)
