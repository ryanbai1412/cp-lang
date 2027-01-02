// expect: ok, output "599994"
// Acceptance for seq/U14 (fixed windows, chunks and adjacent pairs, at n = 10^6), handbook/product/std/sequences-usecases.md.
// At 10^6 the C++ takes under 0.01 s under the case flags; 2e5 keeps the reference interpreter in its 10 s.
let n = 200000
let a = List.filled(n, 1)
var s = 0
for w in a.windows(3):
    s += w.sum()
for (x, y) in a.adjacent:
    s += y - x
print(s)
