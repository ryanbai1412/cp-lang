// expect: ok, output "6 7 8 4 7 5"
// rule: 04b.1.7
var a = [4, 5, 6].rekey(1000000000..1000000003)
let b = a.clone()
a.swap(1000000000, 1000000002)
a[1000000001] += 2
let c = a.rekey(-4..-1)
let k = -3
print(a[1000000000], a[1000000001], a[1000000002] * 2, b.first!, c[k], b[1000000001])
