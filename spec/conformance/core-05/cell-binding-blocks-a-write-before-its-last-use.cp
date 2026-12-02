// expect: E0602
// rule: 05.3.4 05.7.7
// `p` lends `m`'s cell until its last use, so `m` can't change before that.
var m: HashMap<Int, Int> = HashMap()
m[1] = 5
let p = mut m[1]
m.remove(1) // <- here
p += 1
