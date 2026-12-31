// expect: ok, output "2 4"
// engines: next
let a = [3, 1, 4, 1, 5]
let (k, x) = a.items.nth(2)
print(k, x)
