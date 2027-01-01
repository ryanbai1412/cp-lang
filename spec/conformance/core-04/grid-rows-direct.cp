// expect: ok, output "2 3\n0 1"
// rule: 04b.1.12 05.8.2
domain R = 0..2
var g: [R, R]Int = [R, R] (r, c) => Int(r) * 2 + Int(c)
let i = R.first!
let j = R.last!
if j != i:
    swap(mut g[i], mut g.rows[j])
for r in R: print(g[r])
