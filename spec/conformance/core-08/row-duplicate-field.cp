// expect: E0202
// has: "duplicate field `a` in record"
// rule: 08.4.4
let r = (a: 1, a: 2) // <- here
