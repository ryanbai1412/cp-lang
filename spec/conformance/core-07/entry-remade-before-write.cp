// expect: ok, output "16 8"
// rule: R07.9.11
var a = [4, 8]
let doubled = a.map(x => x * 2).max()!
let keyed = a.keyed(by: x => x + 1).max()!
a[1] = 3
print(doubled, keyed)
