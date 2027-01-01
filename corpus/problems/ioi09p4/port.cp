// Source: IOI 2009 P4 (Raisins), https://dmoj.ca/problem/ioi09p4
// limits: 3000 ms, 128 MB
// Problem: an n x m chocolate (n, m <= 50), 1..=1000 raisins per piece. Cut it into single pieces
//   with straight end-to-end cuts of one block at a time; each cut costs the raisins on the block
//   being cut. Print the least total cost.
// Solution: pay[r1, r2, c1, c2], filled over all O(n^2 m^2) sub-blocks, smaller blocks first, is 0
//   for one piece, else the block's raisins (2D prefix sums) plus the best split by a row cut or a
//   column cut.
//   O(n^2 m^2 (n + m)).
// original: corpus/submissions/4817803.cpp
// Bounds: n, m: 1..=50; raisins: 1..=1000
let n: 1..=50 = read()
let m: 1..=50 = read()
domain Row = 1..=n
domain Col = 1..=m
let raisins: [Row, Col]Int = read()
let pre = Prefix<Row, Col, Int>(raisins)

var pay: [Row, Row, Col, Col]0..=4e9 = 0  // an optimum cuts each raisin O(log nm) times
for r1 in Row.rev:
    for r2 in r1..=Row.last!:
        for c1 in Col.rev:
            for c2 in c1..=Col.last!:
                if r1 == r2 and c1 == c2: continue
                let by_row = min(pay[r1, r, c1, c2] + pay[r.next!, r2, c1, c2] for r in r1..r2)
                let by_col = min(pay[r1, r2, c1, c] + pay[r1, r2, c.next!, c2] for c in c1..c2)
                pay[r1, r2, c1, c2] = min(
                    by_row ?? by_col!.val,
                    by_col ?? by_row!.val,
                ) + pre.fold(r1..=r2, c1..=c2)
print(pay[Row.first!, Row.last!, Col.first!, Col.last!])
