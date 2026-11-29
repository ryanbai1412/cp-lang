// expect: R0201
// rule: R08.2.4
// `W(9)` held to `0..P` once `let b: W<7>` fixes `P = 7`: 9 lies outside it.
struct W<const P: Int>(v: 0..P)
let a = W(9)
let b: W<7> = a
print(b.v)
