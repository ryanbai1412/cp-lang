// expect: ok, output "YES NO"
// engines: next
let c = Counter.of([5])
print(yes(c.contains(5)), yes(6 in c))
