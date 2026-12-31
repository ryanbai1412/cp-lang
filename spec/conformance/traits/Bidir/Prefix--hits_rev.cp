// expect: ok, output "4 2\n3 1\n0 0"
// engines: next
for (x, h) in [3, 1].scan(+).hits_rev(): print(x, h.key)
