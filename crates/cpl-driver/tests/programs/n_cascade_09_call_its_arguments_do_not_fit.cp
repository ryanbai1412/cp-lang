// expect: E0303
// rule: diagnostics
// lacks: "expected `Int`"
// lacks: "expected `Str`"
// A call its arguments do not fit is diagnosed there; its value keeps the callee's declared
// `Int`, which no argument decides, so a misuse of it is still said (check.md 4.3). A place
// the declared result does not fit is that same failure: nothing more is said there.
fn f(x: Int) -> Int = x
let y = f(1, 2) // <- here
print(y.nope)
let z: Str = f(1, 2)
