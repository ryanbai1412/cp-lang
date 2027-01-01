// expect: ok, output "3 1"
// rule: 05.5.3
domain D = 0..2
type Counts = [D]Int
fn add(a: Counts, b: Counts) -> Counts = [D] i => a[i] + b[i]
let m = Monoid<Counts>([D] i => 0, add)
let a: Counts = [D] i => i.ord
let b = pow(a, 3, op: m)
print(b[D(1)], a[D(1)])
