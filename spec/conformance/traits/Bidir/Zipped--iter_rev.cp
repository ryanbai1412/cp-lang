// expect: ok, output "2 5\n1 4"
// engines: next
for (x, y) in zip([1, 2, 3], [4, 5]).rev: print(x, y)
