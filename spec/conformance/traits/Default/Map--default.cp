// expect: ok, output "4 1 0"
// engines: next
var m = Map<Int, Map<Int, Int>>()
m[2][3] += 4
print(m[2][3], m.len, Map<Int, Int>.default().len)
