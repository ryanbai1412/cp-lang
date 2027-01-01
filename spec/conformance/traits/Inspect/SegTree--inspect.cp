// expect: ok, output "SegTree(n=2, all=11, values=[5, 6])"
// engines: next
use std.show.{Fmt, Inspect}
var x = SegTree(+, [1, 2], act: add)
x.apply(0..2, 4)
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
