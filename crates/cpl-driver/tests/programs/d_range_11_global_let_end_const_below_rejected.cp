// expect: E0902
// rule: R04.4.24
// A constant below every value a range ending at a top-level `let` can start at is rejected
// when checked. Store the literal directly, since reading a range with `??` widens it to Int.
let m: 1..=1e4 = 7
let x: 1..=m = 0 // <- here
print(x)
