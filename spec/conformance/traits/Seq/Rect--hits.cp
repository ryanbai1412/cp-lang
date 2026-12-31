// expect: ok, output "1 0 1\n2 0 2\n4 1 1\n5 1 2"
// engines: next
domain R = 0..2
domain C = 0..3
let g: [R, C]Int = [R, C] (r, c) => Int(r) * 3 + Int(c)
let q = g[R(0)..=R(1), C(1)..=C(2)]
for (x, h) in q.hits(): print(x, h.key)
