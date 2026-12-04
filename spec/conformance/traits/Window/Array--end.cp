// expect: ok, output "3 4"
// engines: next
domain V = 0..4
let a: [V]Int = [10, 20, 30, 40]
print(a.window(1, 3).end, a.end)
