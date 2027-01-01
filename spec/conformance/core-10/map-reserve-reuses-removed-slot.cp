// expect: ok, output "2 b d\n2 4"
// rule: 10.3.8
var m = Map<Int, Str>()
m.reserve(0)
m[1] = "a"
m[2] = "b"
let _ = m.remove(1)
m.reserve(100)
m[4] = "d"
m.reserve(1)
print(m.len, m[2], m[4])
print(m.keys.collect())
