// expect: ok, output "1 0\n4 1"
// engines: next
let a = [3, 1, 4]
for (x, h) in a[1..].rebase.hits(): print(x, h.key)
