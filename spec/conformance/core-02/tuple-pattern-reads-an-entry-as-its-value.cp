// expect: ok, output "5 1\n5 1"
// rule: R02.5.5
// A tuple pattern opens what a struct with a `@coerce` fn reads as, not its fields: an entry of
// a list of pairs opens as the pair (decision 805).
let pairs = [(3, 7), (5, 1)]
let (u, v) = pairs.find(p => p.0 == 5)!
print(u, v)
if let Some((x, y)) = pairs.max(): print(x, y)
