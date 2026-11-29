// expect: R0202
// rule: 01.5.10
// `1 << 63` is 2^63, one past `Int`'s highest value, so it traps like `*`.
let k = 63
print(1 << k) // <- here
