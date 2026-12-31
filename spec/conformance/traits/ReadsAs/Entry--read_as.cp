// expect: ok, output "10 1"
// engines: next
let e = [5, 9].max()!
print(e.read_as() + 1, e.key)
