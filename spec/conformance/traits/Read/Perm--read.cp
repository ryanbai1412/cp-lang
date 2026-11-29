// expect: ok, output "2 1"
// input: "2 0 1\n"
// engines: next
domain V = 0..3
let p = read<Perm<V>>()
print(p[V(0)], p.inverse()[V(0)])
