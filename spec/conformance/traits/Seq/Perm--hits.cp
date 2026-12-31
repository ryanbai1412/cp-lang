// expect: ok, output "2 0\n0 1\n1 2"
// engines: next
domain V = 0..3
let a: [V]V = [2, 0, 1]
let p = Perm(a)
for (v, h) in p.hits(): print(v, h.key)
