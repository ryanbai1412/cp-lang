// expect: ok, output "3 0\n1 1\n2 2"
// engines: next
var xs = [3, 1, 2]
for (x, h) in xs.keyed().hits(): print(x, h.key)
