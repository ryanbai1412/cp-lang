// expect: ok, output "5 4\n1 3\n4 2"
// engines: next
let a = [3, 1, 4, 1, 5]
for (x, h) in a[2..].hits_rev(): print(x, h.key)
