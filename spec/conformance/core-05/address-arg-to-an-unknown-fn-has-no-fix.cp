// expect: E0503
// rule: 05.2.3
// has: "drop the `&`; a fn that changes an argument takes it as `mut x`"
// C's `&n` given to a fn nothing names: no parameter says which mark it means.
var n = 0
incr(&n) // <- here
