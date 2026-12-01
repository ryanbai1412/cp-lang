// expect: E0603
// rule: 05.10.2
// `next` uses local `c` in place, so it can't be returned; a `move fn` couldn't write `c` either (R05.10.15).
fn counter() -> (() -> Int):
    var c = 0
    fn next() -> Int:
        c += 1
        c
    next // <- here
