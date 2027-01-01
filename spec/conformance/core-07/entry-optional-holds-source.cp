// expect: E0602
// rule: R07.9.11
var a = [4, 8]
let best = a.max()
a.push(12) // <- here
print(best!.key)
