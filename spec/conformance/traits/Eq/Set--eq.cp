// expect: ok, output "YES YES"
// engines: next
let a = Set([3, 1, 2])
print(yes(a == Set([2, 3, 1])), yes(a != Set([1, 2, 4])))
