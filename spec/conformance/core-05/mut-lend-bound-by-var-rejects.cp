// expect: E0403
// rule: 05.3.7
// gap: binding kinds and `mut` re-lends (decision 757) are not implemented yet
// A `mut` lend is bound only by `let`: on it `p = v` writes the place, so a `var` would make `=` mean two things.
var a = [1, 2]
var p = mut a[0] // <- here
p = 3
