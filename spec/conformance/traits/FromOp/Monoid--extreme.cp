// expect: ok, output "YES 3"
// engines: next
let m = Monoid<Int>(Int.MIN, (a, b) => max(a, b))
print(yes(m.extreme() == None), m.monoid().op(2, 3))
