// expect: ok, output "(true)"
// engines: next
use std.show.{Fmt, Inspect}
use std.tuple.{Tuple1}
let x = Tuple1(true)
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
