// expect: E0902
// rule: 04.4.24
// A module-level `let` that keeps a constant is one inside a fn body too.
let n = 20
fn f() -> 0..10 = n // <- here
print(f())
