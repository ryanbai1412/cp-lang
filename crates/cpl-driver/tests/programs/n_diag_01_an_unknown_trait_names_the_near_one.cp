// expect: E0204
// has: "did you mean `Show`?"
// An unknown trait in a bound offers the trait in scope it is a slip for, as an unknown name does.
fn f<T: Shw>(x: T) -> Int = 1  // <- here
print(f(1))
