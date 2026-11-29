// expect: ok, output "2\n0\n1"
// engines: next
domain V = 0..3
let a: [V]V = [2, 0, 1]
let p = Perm(a)
for v in p.iter(): print(v)
