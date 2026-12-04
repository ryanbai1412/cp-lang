// expect: ok, output "1 0 1 0 | 3 1"
// rule: 01.10.1
// A free test fold (`all`, `any`, `count`) takes a generator of several clauses or a filter
// too: its elements are the tests, so `all(p for i in R, j in C)` is `(p ..).all(t => t)`.
domain V = 0..3
let p: [V, V]Int = 1
let full = all(p[i, j] >= 0 for i in V, j in V)
let none = all(p[i, j] > 1 for i in V, j in V)
let even_big = any(x > 5 for x in [1, 8, 2] if x % 2 == 0)
let odd_big = any(x > 5 for x in [1, 8, 2] if x % 2 == 1)
fn b(t: Bool) -> Int = if t: 1 else: 0
print(b(full), b(none), b(even_big), b(odd_big), "|", count(Int(i) + Int(j) == 2 for i in V, j in V), count(x > 1 for x in [1, 2, 3] if x != 3))
