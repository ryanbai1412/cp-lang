// expect: ok, output "1\n2\n3\n4\n5"
// rule: 01.2.5
// `;` splits a top-level line into statements, and each one runs, binding lines too.
var x = 1; print(x)
let y = 2; print(y)
x += 2; print(x); print(x + 1)
if x > 0: x += 2; print(x)
