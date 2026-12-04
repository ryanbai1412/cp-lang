// expect: ok, output "5\n1\n4"
// engines: next
let a = [3, 1, 4, 1, 5]
for x in a[2..].rev: print(x)
