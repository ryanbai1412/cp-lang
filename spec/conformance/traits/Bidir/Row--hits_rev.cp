// expect: ok, output "5 2\n4 1\n3 0"
// engines: next
domain R = 0..2
domain C = 0..3
let g: [R, C]Int = [R, C] (r, c) => Int(r) * 3 + Int(c)
for (x, h) in g[R(1)].hits_rev(): print(x, h.key)
