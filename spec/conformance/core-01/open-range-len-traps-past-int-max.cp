// expect: R0202
// rule: 01.8.4
// An open range's `len` traps only when it is asked for and passes `Int.MAX`.
let s = -5..
print(s.first!)
print(s.len) // <- here
