// expect: ok, output "YES YES"
// engines: next
// Equal strings give equal hash values, and so equal `hash()`.
use std.strings.{RollingHash61}
let h = RollingHash61.new("abab")
print(yes(h.get(0..2).hash() == h.get(2..4).hash()), yes(h.get(0..2).hash() != h.get(1..3).hash()))
