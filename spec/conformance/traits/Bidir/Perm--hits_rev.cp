// expect: ok, output "1 2\n0 1\n2 0"
// engines: next
domain V = 0..3
let a: [V]V = [2, 0, 1]
let p = Perm(a)
for (v, h) in p.hits_rev(): print(v, h.key)
