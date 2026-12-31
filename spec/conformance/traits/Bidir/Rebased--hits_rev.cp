// expect: ok, output "4 1\n1 0"
// engines: next
let a = [3, 1, 4]
for (x, h) in a[1..].rebase.hits_rev(): print(x, h.key)
