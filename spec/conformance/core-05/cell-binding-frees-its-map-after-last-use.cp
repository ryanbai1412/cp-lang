// expect: ok, output "0"
// rule: 05.3.4 05.7.7
// A `mut` cell binding lends its map only until its last use.
var m: HashMap<Int, Int> = HashMap()
m[1] = 5
let p = mut m[1]
p -= 5
let gone = p == 0
if gone: m.remove(1)
print(m.len)
