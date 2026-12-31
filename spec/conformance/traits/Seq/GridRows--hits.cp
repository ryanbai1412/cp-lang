// expect: ok, output "0\n1"
// engines: next
domain R = 0..2
domain C = 0..3
let g: [R, C]Int = [R, C] (r, c) => Int(r) * 3 + Int(c)
for (r, h) in g.rows.hits(): print(h.key)
