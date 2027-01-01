// expect: ok, output "Heap(n=3, next=Some(1))"
// engines: next
use std.show.{Fmt, Inspect}
let x = Heap.of([4, 1, 5])
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
