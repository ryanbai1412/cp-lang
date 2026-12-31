// expect: ok, output "19 1"
// engines: next
let h = [5, 9].map(x => x * 2).max()!
print(h.read_as() + 1, h.key)
