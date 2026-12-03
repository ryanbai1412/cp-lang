// expect: ok, output "7 -1 6 9 -1"
// rule: 02.4.4
// Arithmetic on an optional lifts: `?Int + Int`, `?Int + ?Int` and `Int + ?Int` are `?Int`s,
// `None` when either side is.
let a: ?Int = 3
let b: ?Int = None
print((a + 4) ?? -1, (b + 4) ?? -1, (a * 2) ?? 0, (6 + a) ?? 0, (a - b) ?? -1)
