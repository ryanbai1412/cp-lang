// expect: ok, output "0 1 1 2"
use std.poly.{stirling1_col, stirling2_col, stirling1_row, stirling2_row}
type Z = Mod<998_244_353>
for nn in [0, 1, 6, 75]:
    let rows1: List<List<Z>> = [stirling1_row(i) for i in 0..=nn]
    let rows2: List<List<Z>> = [stirling2_row(i) for i in 0..=nn]
    for k in [0, 1, 2, 5, 80]:
        let c1: List<Z> = stirling1_col(k, nn)
        let c2: List<Z> = stirling2_col(k, nn)
        assert c1.len == nn + 1 and c2.len == nn + 1
        for i in 0..=nn:
            assert c1[i] == (if k <= i: rows1[i][k] else: Z(0))
            assert c2[i] == (if k <= i: rows2[i][k] else: Z(0))
let s1: List<Z> = stirling1_col(1, 3)
print(s1)
