// expect: ok, output ""hi""
// engines: next
use std.show.{Fmt, Inspect}
let x = "hi"
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
