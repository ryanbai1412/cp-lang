// expect: E0806
// has: "cannot infer the type argument `T` for `make`"
// has: "annotate the result"
// lacks: "let x: Int"
fn make<T>() -> List<T> = []
let xs = make() // <- here
