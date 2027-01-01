// expect: ok, output "20 10 30"
// rule: 07.4.5
// nth reads a zero-based position. get reads a key of the declared domain.
domain V = 1..=3
let a: [V]Int = [V] v => 10 * Int(v)
print(a.nth(1), a.get(V(1)), a.nth(V.last!.ord))
