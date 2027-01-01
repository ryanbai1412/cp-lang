// expect: E0205
// rule: 06.1.7
// The same helper runs two different callbacks. Only the second reads k.
fn zero() -> Int = 0
fn value() -> Int = k
fn invoke(f: () -> Int) -> Int = f()
fn both() -> Int = invoke(zero) + invoke(value)
print(both()) // <- here
let k: Int = 7
