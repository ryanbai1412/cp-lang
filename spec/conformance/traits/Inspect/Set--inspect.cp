// expect: ok, output "{1, 3}"
// engines: next
use std.show.{Fmt, Inspect}
let x = Set([3, 1, 3])
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
