// expect: ok, output "8"
// rule: R07.9.11
var a = [4, 8]
let best = a.max()!.clone()
a[1] = 3
print(best)
