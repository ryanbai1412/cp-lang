// expect: ok, output "9 1\n5 0"
// engines: next
for (p, h) in [5, 9].items.hits_rev(): print(p._1, h.key)
