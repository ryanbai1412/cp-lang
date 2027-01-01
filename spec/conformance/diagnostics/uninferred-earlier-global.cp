// expect: E0806
// has: "cannot infer the type argument `T` for `Window`"
// A later statement leaves the generic function's operand type unresolved.
fn first<T: Clone>(a: T, b: T) -> T = a.clone()
var w = Window(first) // <- here
assert w.all == None
