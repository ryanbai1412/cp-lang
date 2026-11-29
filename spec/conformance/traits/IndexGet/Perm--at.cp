// expect: ok, output "2 1"
// engines: next
domain V = 0..3
let a: [V]V = [2, 0, 1]
let p = Perm(a)
print(p.at(V(0)), p[V(2)])
