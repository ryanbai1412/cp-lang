// expect: ok, output "0 5\n2 12\n2 7"
// engines: next
let xs = [5, 12, 7]
for (k, v) in xs.keyed(by: x => x % 5).items: print(k, v)
