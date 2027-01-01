// expect: E0401
// rule: 05.4.3 05.10.6
// A nested fn's plain parameter is read-only, as a top-level fn's is.
fn go() -> Int:
    fn bump(x: Int) -> Int:
        x += 1 // <- here
        x
    bump(1)
print(go())
