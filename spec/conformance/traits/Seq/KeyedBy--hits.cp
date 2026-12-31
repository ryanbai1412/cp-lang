// expect: ok, output "5 0\n12 2\n7 2"
// engines: next
let xs = [5, 12, 7]
for (x, h) in xs.keyed(by: x => x % 5).hits(): print(x, h.key)
