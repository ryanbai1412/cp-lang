// expect: ok, output "5\n12\n7"
// engines: next
let xs = [5, 12, 7]
for x in xs.keyed(by: x => x % 5): print(x)
