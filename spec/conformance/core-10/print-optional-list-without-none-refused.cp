// expect: E0606
// rule: R10.3.7
// has: "`?Int` may be None, and `Show` needs the `Int` inside"
// engines: next
let xs: List<?Int> = [Some(1), None]
print(xs)  // <- here
