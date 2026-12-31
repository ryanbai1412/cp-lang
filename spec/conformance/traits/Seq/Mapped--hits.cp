// expect: ok, output "10 0\n18 1"
// engines: next
for (x, h) in [5, 9].map(x => x * 2).hits(): print(x, h.key)
