// expect: E0203
// has: "`f.fold(l..=l)`"
var f = Fenwick<0..4>()
let l = 1
print(f.sum(l..=l)) // <- here
