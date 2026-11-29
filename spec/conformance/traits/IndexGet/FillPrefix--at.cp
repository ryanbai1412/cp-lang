// expect: ok, output "5 12 5 12"
// engines: next
// A `Prefix` being filled reads as a built one: a position as the fold through it, a cut as the fold left of it (R07.1.6).
use std.seq.{IndexGet}
fn get<K, T, S: IndexGet<K, T>>(s: S, k: K) -> T = s.at(k)
domain D = 0..3
var f = Prefix<D, Int>.filling()
f.set(0, 5)
f.set(1, 7)
print(get(f, D(0)), get(f, D(1)), get(f, D.cuts.nth(1)), get(f, D.cuts.nth(2)))
