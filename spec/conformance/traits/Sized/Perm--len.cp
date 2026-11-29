// expect: ok, output "3"
// engines: next
domain V = 0..3
let a: [V]V = [2, 0, 1]
print(Perm(a).len)
