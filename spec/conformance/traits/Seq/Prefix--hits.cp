// expect: ok, output "0 0\n3 1\n4 2\n6 3"
// engines: next
for (x, h) in [3, 1, 2].scan(+).hits(): print(x, h.key)
