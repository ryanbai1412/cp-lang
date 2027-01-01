// expect: ok, output "1\n2 1\n1 5"
// rule: 01.10.1 07.9.8
// Keyed maxima keep their domain. A walk of coordinates returns the winning pair.
domain R = 0..3
let t: [R]Int = [R] r => (r.ord * 2) % 3
let m: ?R = t.max().map(.key)
print(m!.ord)
fn pairs() -> yields (Int, Int):
    for i in 0..3, j in 0..2: yield (i, j)
print(pairs().max(by: p => p.0 * p.1)!)
print([(0, 3), (1, 5), (2, 4)].max(by: .1)!.val)
