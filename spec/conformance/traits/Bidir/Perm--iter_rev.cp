// expect: ok, output "1\n0\n2"
// engines: next
domain V = 0..3
let a: [V]V = [2, 0, 1]
let p = Perm(a)
for v in p.iter_rev(): print(v)
