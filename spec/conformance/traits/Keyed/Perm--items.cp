// expect: ok, output "0 2\n1 0\n2 1"
// engines: next
domain V = 0..3
let a: [V]V = [2, 0, 1]
let p = Perm(a)
for (k, v) in p.items(): print(k, v)
