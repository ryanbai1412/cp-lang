// expect: ok, output "5 0 5 0 5 0"
// input: "5\n"
// The first row has n cells. Every wider window selects an empty row.
use std.sparse.{SparseTable, DisjointSparseTable, SparseTable2D}
let n: 2..=4096 = read()
domain D = 1..=n
domain C = 0..2
fn shorter(a: List<Int>, b: List<Int>) -> List<Int> = if a.len < b.len: a.clone() else: b.clone()
let a = [D] i => List.filled(if i.ord == 0: n else: 0, 7)
let st = SparseTable(shorter, a)
let dst = DisjointSparseTable(shorter, a)
let grid = SparseTable2D(shorter, [D, C] (i, j) => if j.ord == 0: a[i].clone() else: [])
print(st.get(D.first!).len, st.all.len, dst.get(D.first!).len, dst.all.len,
    grid.get(D.first!, C.first!).len, grid.fold(D, C).len)
