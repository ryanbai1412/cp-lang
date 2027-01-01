// expect: ok, output "Dsu(components=2, roots=[0, 1, 0])"
// engines: next
use std.show.{Fmt, Inspect}
var x = Dsu<0..3>()
x.unite(0, 2)
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
