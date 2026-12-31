// expect: ok, output "YES NO"
// engines: next
let a = [5, 9, 5]
print(yes(a.items[0] < a.items[2]), yes(a.items[1] < a.items[0]))
