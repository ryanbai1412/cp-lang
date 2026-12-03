// expect: E0201
// rule: diagnostics
// lacks: "ambiguous"
// An element read from a list built of an error is that error again: the call on it has no type
// to choose its trait by.
fn cube(m: Int) -> Int:
    domain U = 1..=m
    let layer = [oops for z in U] // <- here
    layer[0].fold(U.first!..=U.first!, U.first!..=U.first!)
print(cube(3))
