// expect: ok, output "1 10"
// rule: R07.9.8
var m = Map<Int, Int>()
m[1] = 10
m[5] = 50
let f = m.last_le(4)!
print(f.key, f)
