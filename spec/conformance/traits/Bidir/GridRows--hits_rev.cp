// expect: ok, output "1\n0"
// engines: next
domain R = 0..2
domain C = 0..3
let g: [R, C]Int = [R, C] (r, c) => Int(r) * 3 + Int(c)
for (r, h) in g.rows.hits_rev(): print(h.key)
