// expect: ok, output "10\n2\n8\n2\n6"
// engines: next
let a = [3, 1, 4, 1, 5]
for x in a.map(x => x * 2).rev: print(x)
