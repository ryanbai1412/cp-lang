// expect: ok, output "YES YES NO"
// engines: next
let a = Set([3, 1, 2])
print(yes(Set([1, 2]) < a), yes(a < Set([1, 4])), yes(a < Set([2, 3, 1])))
