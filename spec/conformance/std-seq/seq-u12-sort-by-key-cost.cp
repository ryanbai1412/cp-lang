// expect: ok, output "9999 0 9999"
// Acceptance for seq/U12 (sort or sorted by key, descending, stable, at n = 10^6), handbook/product/std/sequences-usecases.md.
// At 10^6 the C++ takes 0.14 s under the case flags; 10^4 keeps the reference interpreter in its 10 s.
let n = 10000
var a = [0..n] i => (i * 7919) % n
a.sort(by: x => -x)
let ord = a.keys.sorted(by: i => a[i])
print(a[0], a[n - 1], ord[0])
