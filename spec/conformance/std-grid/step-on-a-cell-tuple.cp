// expect: ok, output "1 0\n2"
// rule: 04b.5.1
// A `(Row, Col)` cell takes the grid's `step`, not the prelude's sequence `step`.
domain R = 0..2
domain C = 0..3
let p = (R(0), C(0))
if let q = p.step(Dir4.down): print(Int(q.0), Int(q.1))
print([Dir4.up, Dir4.right, Dir4.down, Dir4.left].filter(d => p.step(d) != None).count())
