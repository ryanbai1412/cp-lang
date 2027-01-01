// expect: ok, output "{1: true, 2: false}"
// engines: next
use std.show.{Fmt, Inspect}
var x = Map<Int, Bool>()
x[2] = false
x[1] = true
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
