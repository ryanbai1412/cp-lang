// expect: ok, output "5 0\n9 1\n2 2"
// engines: next
let a = [5, 9, 2]
for (x, h) in a.rev.hits_rev(): print(x, h.key)
