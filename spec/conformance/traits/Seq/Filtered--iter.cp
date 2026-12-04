// expect: ok, output "3\n4\n5"
// engines: next
let a = [3, 1, 4, 1, 5]
for x in a.filter(x => x > 1): print(x)
