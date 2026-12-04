// expect: ok, output "12 5"
// engines: next
// Row `r`, the same view as `g[r]`.
domain R = 0..2
domain C = 0..3
let g: [R, C]Int = [R, C] (r, c) => Int(r) * 3 + Int(c)
print(g.rows[R(1)].sum(), g.rows[R(1)][C(2)])
