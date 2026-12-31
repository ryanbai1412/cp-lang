// expect: ok, output "9 1\n5 0"
// engines: next
var xs = [5, 9]
for (x, h) in xs.hits_rev(): print(x, h.key)
