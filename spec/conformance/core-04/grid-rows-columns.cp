// expect: ok, output "4 3 2\n14 13 12"
// rule: 04b.1.12 05.8.2
domain R = 0..2
domain C = 2..5
var g: [R, C]Int = [R, C] (r, c) => Int(r) * 10 + Int(c)
let i = C.first!
let j = C.last!
if j != i:
    swap(mut g.cols[i], mut g.cols[j])
for r in R: print(g.rows[r])
