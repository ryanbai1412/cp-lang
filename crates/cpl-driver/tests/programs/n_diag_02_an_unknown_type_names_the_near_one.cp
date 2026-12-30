// expect: E0204
// has: "did you mean `Vec`?"
// An unknown type in a signature offers the type in scope it is a slip for.
fn f(v: Vectr<Int>) -> Int = 1  // <- here
print(f([1]))
