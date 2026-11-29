// expect: R0001
// rule: 01.5.10
// A shift's amount must be in 0..64 on `Int`.
let k = 64
print(1 << k) // <- here
