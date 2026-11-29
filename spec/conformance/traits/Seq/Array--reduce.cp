// expect: ok, output "9"
// engines: next
domain V = 0..3
let a: [V]Int = [4, 9, 2]
print(a.reduce((x, y) => max(x, y)) ?? -1)
