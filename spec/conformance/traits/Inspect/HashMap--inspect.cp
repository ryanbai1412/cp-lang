// expect: ok, output "{3: true}"
// engines: next
use std.show.{Fmt, Inspect}
var x = HashMap<Int, Bool>()
x[3] = true
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
