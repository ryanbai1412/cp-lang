// expect: ok, output "8 9"
// rule: 02.10.4
domain V = 1..3
fn pick(xs: [V]T, v: V) -> lends T = xs[v]
fn first(xs: [D]Int, i: D) -> Int = xs[i]
let a: [V]Int = [V] i => Int(i) + 7
print(pick(a, V(1)), first(a, V(2)))
