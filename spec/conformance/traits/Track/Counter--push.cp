// expect: ok, output "2"
// engines: next
use std.hashmap.{Counter}
var c: Counter<Char, Int> = Counter()
c.push('a')
c.push('a')
print(c['a'])
