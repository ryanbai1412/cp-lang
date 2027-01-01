// expect: ok, output "8\n12"
// rule: R07.9.11
var a = [4, 8]
let best = a.max()!
print(best)
a.push(12)
print(a.max()!)
