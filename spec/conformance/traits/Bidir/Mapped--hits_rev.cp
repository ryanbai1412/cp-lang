// expect: ok, output "18 1\n10 0"
// engines: next
for (x, h) in [5, 9].map(x => x * 2).hits_rev(): print(x, h.key)
