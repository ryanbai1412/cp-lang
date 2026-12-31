// expect: ok, output "YES NO NO YES"
// engines: next
// Cell by cell in walk order, a prefix first.
domain V = 0..3
let a: [V]Int = [1, 2, 3]
let b: [V]Int = [1, 3, 0]
let short: [Int]Int = [1, 2]
let long: [Int]Int = [1, 2, 3]
print(yes(a < b), yes(b < a), yes(a < a), yes(short < long))
