// expect: ok, output "0 3\n1 12"
// engines: next
domain R = 0..2
domain C = 0..3
let g: [R, C]Int = [R, C] (r, c) => Int(r) * 3 + Int(c)
for (r, row) in g.rows.items: print(Int(r), row.sum())
