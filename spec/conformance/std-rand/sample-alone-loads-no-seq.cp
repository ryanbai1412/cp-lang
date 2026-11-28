// expect: ok, output "2 3"
// Rng.sample from a program that imports nothing but std.rand: the `Positional` bound its body
// reads `len` and `nth` through comes with std.rand, so the program needs no `use std.seq`.
use std.rand.{Rng}
var r = Rng(9)
print(r.sample(2, from: [5, 6, 7]).len, r.sample(3, from: [5, 6, 7]).len)
