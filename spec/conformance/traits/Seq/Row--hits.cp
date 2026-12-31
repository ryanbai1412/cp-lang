// expect: ok, output "3 0\n4 1\n5 2"
// engines: next
domain R = 0..2
domain C = 0..3
let g: [R, C]Int = [R, C] (r, c) => Int(r) * 3 + Int(c)
for (x, h) in g[R(1)].hits(): print(x, h.key)
