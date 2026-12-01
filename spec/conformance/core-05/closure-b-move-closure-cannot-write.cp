// expect: E0609
// rule: 05.10.15
// gap: move closures (decision 768) are not implemented yet
fn counter() -> (() -> Int):
    var c = 0
    move fn next() -> Int:
        c += 1 // <- here
        c
    next
