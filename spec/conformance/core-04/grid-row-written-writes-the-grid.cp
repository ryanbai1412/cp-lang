// expect: ok, output "0 0 7 0\n0 7 1\n0 0 0 0\n3 9 7 4\n5 2 1 0\n0 3 5"
// rule: 05.3.3 04b.1.12
// Writing through a fresh row or column updates the grid. Named read lends stay immutable (R05.3.8).
use std.seq.Row
domain R = 0..3
domain C = 0..4
fn total(row: Row<R, C, Int>) -> Int = row.sum()
var g: [R, C]Int = 0
g[R(1)].at(C(2)) = 7
assert total(g[R(1)]) == 7
print(g[R(1)])
g[.., C(2)][R(0)] = 1
g[.., C(2)].reverse()
print(g[.., C(2)])
g[R(1), C(0)] = 5
g[R(1), C(1)] = 9
g[R(1), C(3)] = 4
g[R(0), C(2)] = 0
for c in C: g[R(2)].at(c) = 3 - Int(c)
g[.., C(0)].sort()
for r in R: print(g[r])
print(g[R(0), C(0)], g[R(1), C(0)], g[R(2), C(0)])
