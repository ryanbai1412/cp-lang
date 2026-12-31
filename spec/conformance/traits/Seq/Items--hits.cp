// expect: ok, output "5 0\n9 1"
// engines: next
for (p, h) in [5, 9].items.hits(): print(p._1, h.key)
