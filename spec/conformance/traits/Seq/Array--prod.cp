// expect: ok, output "24 1"
// engines: next
// `prod()`: the product of the elements, `T.one` when empty.
domain V = 0..3
domain Z = 0..0
let a: [V]Int = [2, 3, 4]
let z: [Z]Int = []
print(a.prod(), z.prod())
