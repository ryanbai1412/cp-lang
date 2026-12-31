// expect: E0302
// rule: 07.5.11
domain V = 0..3
fn first(a: [V]Int) -> Int = a[V(0)]
let f: ([V]Int) -> Int = first
let a: [V]Int = [1, 2, 3]
print(f(a[V(1)..])) // <- here
