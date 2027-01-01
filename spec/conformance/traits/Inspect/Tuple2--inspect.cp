// expect: ok, output "(true, 2)"
// engines: next
use std.show.{Fmt, Inspect}
let x = (true, 2)
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
