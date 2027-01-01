// expect: ok, output "[None, Some(3)]"
// engines: next
use std.show.{Fmt, Inspect}
let x: List<?Int> = [None, Some(3)]
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
