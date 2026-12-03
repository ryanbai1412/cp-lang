// expect: E0302
// rule: 02.5.5
// engines: next
// has: "a tuple pattern of 2 cannot match a `U`"
// Only a struct has fields to open: a tuple pattern on a domain value is one mismatch, not an
// internal error and not silent error-typed names.
domain U = 0..3
let (u, v) = U(1) // <- here
print(u)
