// expect: ok, output "(seen: false, count: 3)"
// engines: next
use std.show.{Fmt, Inspect}
let x = (seen: false, count: 3)
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
