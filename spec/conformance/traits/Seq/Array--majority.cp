// expect: ok, output "2 3"
// engines: next
domain V = 0..5
let a: [V]Int = [2, 7, 2, 2, 5]
let m = a.majority()!
print(m.val, m.count)
