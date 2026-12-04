// expect: E0302
// rule: 04.3.4
// An axis is keyed by the binding its ends read, not the name: a new `let n` is a new axis.
let n = 3
let a: [0..=n]Int = [0..=n] i => i
let n = 4
let b: [0..=n]Int = a // <- here
print(b[1])
