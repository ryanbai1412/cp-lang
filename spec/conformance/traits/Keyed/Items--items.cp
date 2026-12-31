// expect: ok, output "0 3\n1 1\n2 4\n3 1\n4 5"
// engines: next
let a = [3, 1, 4, 1, 5]
for (k, (_, x)) in a.items.items: print(k, x)
