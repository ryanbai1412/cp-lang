// expect: ok, output "b a"
// engines: next
use std.marks.{Interner}
var t = Interner<Str>()
for w in ["b", "a", "b"]: t.id(w)
print(t)
