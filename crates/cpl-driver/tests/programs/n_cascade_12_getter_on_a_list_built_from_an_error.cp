// expect: E0201
// rule: diagnostics
// lacks: "ambiguous"
// A list built of an error meets its traits at the error: `layer.last!` is that error again,
// so the call on it has no type to choose its trait by.
fn cube(m: Int) -> Int:
    domain U = 1..=m
    let layer = [oops for z in U] // <- here
    layer.last!.fold(U.first!..=U.first!, U.first!..=U.first!)
print(cube(3))
