// expect: ok, output "5 -1"
// engines: next
domain V = 0..3
let a: [V]Int = [1, 5, 9]
print(a.find(x => x > 3) ?? -1, a.find(x => x > 10) ?? -1)
