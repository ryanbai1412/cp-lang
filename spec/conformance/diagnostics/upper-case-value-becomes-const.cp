// expect: E0208
// has: "make it a `const`"
// A C++ constant `N` is a top-level `let` of a literal here; a `const` may be named so (R01.6.3).
let N = 5  // <- here
print(N)
