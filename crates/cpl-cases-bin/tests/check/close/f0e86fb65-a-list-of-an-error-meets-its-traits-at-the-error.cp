// f0e86fb65: a list built of an error meets its traits at the error. `layer.last!` is that
// error again, so the call on it is the error, never an unknown that two traits' impls would
// both fit: no ambiguity beside the one E0201.
fn cube(m: Int) -> Int:
    domain U = 1..=m
    let layer = [oops for z in U]
//               ^^^^ E0201
    layer.last!.fold(U.first!..=U.first!, U.first!..=U.first!)
//  ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^ <error>
print(cube(3))
