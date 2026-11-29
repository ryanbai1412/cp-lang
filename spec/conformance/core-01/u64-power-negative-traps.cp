// expect: R0001
// rule: 01.5.8
// A `U64` to a negative `Int` power traps, as on `Int` and `I128`.
let k = -1
print(U64(2) ** k) // <- here
