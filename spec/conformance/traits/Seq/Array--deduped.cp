// expect: ok, output "1 2 1"
// engines: next
domain V = 0..5
let a: [V]Int = [1, 1, 2, 2, 1]
print(a.deduped())
