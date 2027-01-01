// expect: E0606
use std.strings.{DynamicHash}
domain P = 0..5
domain Q = 0..5
let h = DynamicHash<Q>([P] p => p.ord) // <- here
print(h.len)
