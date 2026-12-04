// expect: ok, output "4 1"
// engines: next
// `m[k] = v` inserts or replaces; `V` needs no default.
struct P(a: Int)
var m: SortedMap<Int, P> = SortedMap()
m[1] = P(3)
m[1] = P(4)
print(m[1].a, m.len)
