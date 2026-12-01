// expect: E0608
// rule: 05.2.4
// A generic body is checked once, so a `T` moves as a heap value would, whatever `T` a call picks.
fn both<T>(var x: T) -> (T, T):
    let y = x
    (y, x) // <- here
print(both(1))
