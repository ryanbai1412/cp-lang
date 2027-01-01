// expect: ok, output "23 24 25 13 23\n49 49\n42 42"
// rule: 04b.1.12
// Retained views keep the original cells. Fresh hits see the write in both fields.
domain R = 1..3
domain C = 3..6
var g: [R, C]Int = [R, C] (r, c) => Int(r) * 10 + Int(c)
let rows = g.rows.sorted(by: r => -r.sum())
let cols = g.cols.collect()
g[R(2), C(3)] = 0
print(rows[0].collect(), cols[0].collect())
for (row, h) in g.rows.hits_rev():
    print(row.sum(), h.val.sum())
