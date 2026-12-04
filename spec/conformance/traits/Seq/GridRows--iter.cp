// expect: ok, output "3\n12"
// engines: next
// The rows in `R` order, each lent.
domain R = 0..2
domain C = 0..3
let g: [R, C]Int = [R, C] (r, c) => Int(r) * 3 + Int(c)
for row in g.rows: print(row.sum())
