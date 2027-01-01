// expect: ok, output "[[false, false], [false, false]]"
// engines: next
use std.show.{Fmt, Inspect}
domain R = 0..2
domain C = 0..2
let x = [(R, C)]false
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
