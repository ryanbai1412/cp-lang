// expect: ok, output "-30 10 5 -50"
// rule: 04b.1.5
// An array over a range of Ints keeps the range's keys, a negative low end included.
let a = [-3..2] k => k * 10
var s = 0
for k in a.keys: s += a[k]
print(a[-3], a[1], a.len, s)
