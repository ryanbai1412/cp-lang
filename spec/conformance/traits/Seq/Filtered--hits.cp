// expect: ok, output "3 0\n4 2"
// engines: next
let a = [3, 1, 4]
for (x, h) in a.filter(x => x > 1).hits(): print(x, h.key)
