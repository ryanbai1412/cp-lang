// expect: ok, output "12 YES"
// input: "3\n"
// rule: 06.4.1
// `@memo(array)` keys a declared domain and a fieldless enum, both bounded types the rule
// names: each has finitely many positions, so the dense table has an end.
let n: 1..=10 = read()
domain V = 1..=n
enum E = A | B
@memo(array)
fn f(v: V, e: E) -> Int = if e == E.A: Int(v) else: 10 + Int(v)
var ok = true
for v in V:
    ok = ok and f(v, E.A) == Int(v) and f(v, E.B) == 10 + Int(v)
print(f(V(2), E.B), yes(ok))
