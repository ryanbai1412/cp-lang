// expect: E0403
// rule: 05.3.7
// A `mut` lend is bound only by `let`: on it `p = v` writes the place, so a `var` would make `=` mean two things.
var a = [1, 2]
var p = mut a[0] // <- here
p = 3
