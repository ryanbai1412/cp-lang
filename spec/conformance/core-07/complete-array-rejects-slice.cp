// expect: E0302
// rule: 07.5.11
domain V = 1..=4
fn start(a: Array<V, Int>) -> Int = a[V(1)]
let a = [V] v => Int(v)
print(start(a[V(2)..])) // <- here
