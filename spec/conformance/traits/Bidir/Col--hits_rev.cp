// expect: ok, output "4 1\n1 0"
// engines: next
domain R = 0..2
domain C = 0..3
let g: [R, C]Int = [R, C] (r, c) => Int(r) * 3 + Int(c)
for (x, h) in g[.., C(1)].hits_rev(): print(x, h.key)
