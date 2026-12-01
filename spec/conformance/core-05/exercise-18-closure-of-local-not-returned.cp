// expect: E0603
// rule: 05.10.2
// `next` writes local `c`, so it captures `c` by reference and can't be returned.
fn counter() -> (() -> Int):
    var c = 0
    fn next() -> Int:
        c += 1
        c
    next // <- here
