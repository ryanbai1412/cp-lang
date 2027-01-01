// expect: ok, output "Rooted(root=1, parents=[Some(1), None])"
// engines: next
use std.show.{Fmt, Inspect}
domain V = 0..2
let adj: [V]List<V> = [[1], [0]]
let x = Rooted(adj, root: 1)
var text = Str()
x.inspect(mut text, Fmt(None, 0, None))
print(text)
