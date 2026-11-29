// expect: ok, output "3"
// engines: next
domain V = 0..4
let a: [V]Int = [3, 1, 4, 2]
print(a.inversions())
