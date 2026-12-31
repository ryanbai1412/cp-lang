// expect: ok, output "2 2\n9 1\n5 0"
// engines: next
let a = [5, 9, 2]
for (x, h) in a.rev.hits(): print(x, h.key)
