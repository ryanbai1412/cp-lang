// expect: ok, output "4 2\n1 3\n5 4"
// engines: next
let a = [3, 1, 4, 1, 5]
for (x, h) in a[2..].hits(): print(x, h.key)
