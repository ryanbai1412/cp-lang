// expect: ok, output "NO 6"
// engines: next
let m = Monoid<Int>(1, (a, b) => a * b)
print(yes(m.multiplies()), m.monoid().op(2, 3))
