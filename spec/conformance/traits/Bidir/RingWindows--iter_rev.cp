// expect: ok, output "2 0\n1 2\n0 1"
// engines: next
for w in [1, 2, 3].ring.windows(2).iter_rev(): print(w.each().collect())
