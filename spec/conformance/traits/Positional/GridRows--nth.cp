// expect: ok, output "12 3"
// engines: next
domain R = 0..2
domain C = 0..3
let g: [R, C]Int = [R, C] (r, c) => Int(r) * 3 + Int(c)
print(g.rows.nth(1).sum(), g.rows.nth(0).sum())
