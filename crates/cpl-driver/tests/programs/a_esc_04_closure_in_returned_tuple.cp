// expect: E0603
// rule: R05.7.8
// A closure over a local `var`, returned inside a tuple: the closure that captures it is the error.
fn make() -> (Int, () -> Int):
    var c = 0
    let f = () => { c += 1; c }  // <- here
    (1, f)
let (a, g) = make()
print(a, g())
