// expect: E0303
// rule: 08.2.5
// A generic type written without its arguments names no type; the checker used to index its
// missing argument and crash (`let xs: List = ..`, `(Optional, Int)`).
let xs: List = [1, 2] // <- here
print(xs.len)
