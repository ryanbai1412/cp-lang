// expect: ok, output "2 7\n1 6\n0 5"
// engines: next
for (k, x) in [5, 6, 7].rev.items:
    print("{k} {x}")
