// expect: ok, output "5\n14"
// rule: 05.10.14
// The tracker shape: stored callbacks write `cur`, and the owner writes it between uses.
struct Track(add: Int -> (), remove: Int -> ())
var cur = 0
let t = Track(x => cur += x, x => cur -= x)
t.add(5)
print(cur)
t.remove(2)
cur += 10
t.add(1)
print(cur)
