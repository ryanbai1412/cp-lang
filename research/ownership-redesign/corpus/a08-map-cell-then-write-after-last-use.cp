// expect: ok
// idiom: A8
var m = Map<Int, Int>()
m[1] = 0
let p = mut m[1]
p += 2
let gone = p == 2
if gone: m.remove(1)
print(m.len)
