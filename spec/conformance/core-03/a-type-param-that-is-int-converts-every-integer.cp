// expect: ok, output "7 -7\n2 0"
// rule: 03.1.4
// `V(x)` with `V = Int` converts like `Int(x)`: every integer is one, so nothing is checked.
fn conv<V: Domain>(x: Int) -> V = V(x)
print(conv<Int>(7), conv<Int>(-7))
let c = Counter([3, 1, 3])
print(c[3], c[2])
