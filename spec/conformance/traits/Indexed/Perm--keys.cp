// expect: ok, output "3 YES"
// engines: next
domain V = 0..3
let a: [V]V = [2, 0, 1]
let p = Perm(a)
print(p.keys.len, yes(p.keys == V))
