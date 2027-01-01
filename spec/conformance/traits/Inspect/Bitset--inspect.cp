// expect: ok, output "Bitset(n=5, set=[3])"
// engines: next
use std.show.{Fmt, Inspect}
var x = Bitset<0..5>()
let _ = x.add(3)
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
