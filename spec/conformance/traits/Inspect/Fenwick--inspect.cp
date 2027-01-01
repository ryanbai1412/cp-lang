// expect: ok, output "Fenwick(n=2, values=[8, 1])"
// engines: next
use std.show.{Fmt, Inspect}
var x = Fenwick([3, 1])
x.add(0, 5)
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
