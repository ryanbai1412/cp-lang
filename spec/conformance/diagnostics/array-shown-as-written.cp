// expect: E0302
// rule: 04.4.30
// engines: next
// has: "expected `[3]Int`, found `Str`"
// A message writes an array type as the program does, `[3]Int`, and a tuple as `(A, B)`.
var a: [3]Int = "s" // <- here
print(a[0])
