// expect: ok, output "Deque(n=2, front=Some(2), back=Some(4))"
// engines: next
use std.show.{Fmt, Inspect}
var x = Deque<Int>()
x.push(2)
x.push(4)
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
