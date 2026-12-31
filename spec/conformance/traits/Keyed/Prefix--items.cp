// expect: ok, output "0 0\n1 3\n2 4\n3 6"
// engines: next
domain V = 0..3
let a: [V]Int = [3, 1, 2]
for (v, t) in a.scan(+).items(): print(v, t)
