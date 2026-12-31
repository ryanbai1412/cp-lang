// expect: ok, output "7 2\n5 0"
// engines: next
let a = [5, 6, 7]
for (x, h) in a.filter(x => x != 6).hits_rev(): print(x, h.key)
