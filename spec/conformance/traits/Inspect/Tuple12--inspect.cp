// expect: ok, output "(true, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)"
// engines: next
use std.show.{Fmt, Inspect}
let x = (true, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12)
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
