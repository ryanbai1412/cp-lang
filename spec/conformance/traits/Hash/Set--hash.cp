// expect: ok, output "YES 9"
// engines: next
let a = Set([3, 1, 2])
let b = Set([2, 1, 3])
var table = HashMap<Set<Int>, Int>()
table[a] = 9
print(yes(a.hash() == b.hash()), table[b])
