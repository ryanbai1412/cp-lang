// expect: ok, output "11 -1"
// engines: next
use std.dp.{LineAt}
fn value<K, L: LineAt<K>>(l: L, x: Int) -> K = l.at(x)
print(value(Line(2, 3), 4), value(Line(-1, 0), 1))
