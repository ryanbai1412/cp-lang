// expect: ok, output "5\n6"
// rule: 04.4.6
domain V = 1..=5
let a = [V] v => Int(v)
for b in [true, false]:
    print(a[(if b: V.cuts(1) else: V.cuts(0))..V.cuts(3)].sum())
