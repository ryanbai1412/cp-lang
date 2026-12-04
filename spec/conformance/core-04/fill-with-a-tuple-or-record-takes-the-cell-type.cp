// expect: ok, output "1 2 0 3"
// rule: 04.8.10
// A tuple or record filling a declared array is checked as its cell, so its integers become the
// cell's `Mod` fields, as a bare literal fill's do.
type Z = Mod<7>
type W = (a: Z, b: Z)
domain D = 0..3
var w: [D]W = (a: 8, b: 2)
var t: [D](Z, Int) = (7, 3)
print(w[D(1)].a, w[D(2)].b, t[D(0)].0, t[D(2)].1)
