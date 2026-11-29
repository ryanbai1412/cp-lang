// expect: R0202
// rule: 01.5.10
// A negative `x << k` past `Int` traps like `*`: -2^62 * 2 is not an `Int`.
let x = -(2 ** 62)
print(x << 1) // <- here
