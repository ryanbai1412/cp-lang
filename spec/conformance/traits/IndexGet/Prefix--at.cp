// expect: ok, output "1 3 6 3"
// engines: next
// `Prefix` reads a position as the fold through it and a cut as the fold left of it (R07.1.6).
use std.seq.{IndexGet}
fn get<K, T, S: IndexGet<K, T>>(s: S, k: K) -> lends(s) T = s.at(k)
domain D = 0..3
let a: [D]Int = [1, 2, 3]
let p = a.scan(+)
print(get(p, D(0)), get(p, D(1)), get(p, D(2)), get(p, D.cuts.nth(2)))
