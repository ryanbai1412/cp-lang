// expect: ok, output "3\n8"
// rule: 04.2.29
// R04.2.29: a domain over a list has one position per element.
domain V = [4, 5, 6]
var s = 0
for v in V: s += 1
print(s)

// Resolving the getter can solve the earlier list literal's pending bounds.
let arr = [1, 2, 3]
domain Bits = arr.keys
print(Bits.subsets.count)
