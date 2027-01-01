// expect: ok, output "YES\nYES"
use std.strings.{DynamicHash}
domain P = 4..9
var h = DynamicHash([P] p => p.ord % 2)
print(yes(h.get(P(4)..P(6)) == h.get(P(6)..P(8))))
h.set(P(4), 1)
print(yes(h.get(P(4)..P(6)) != h.get(P(6)..P(8))))
