// expect: E0303
// rule: diagnostics
// lacks: "expected `Int`"
// A call its arguments do not fit is diagnosed there; its value keeps the callee's declared
// `Int`, which no argument decides, so a misuse of it is still said (check.md 4.3).
fn f(x: Int) -> Int = x
let y = f(1, 2) // <- here
print(y.nope)
let z: Str = f(1, 2)
