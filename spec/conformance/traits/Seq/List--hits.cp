// expect: ok, output "5 0\n9 1"
// engines: next
var xs = [5, 9]
for (x, h) in xs.hits(): print(x, h.key)
