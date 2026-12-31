// expect: E0302
// has: "unary `+` needs a number, but `s` is `Str`"
// Unary `+` takes only a number (decision 98).
let s = "ab"
print(+s)  // <- here
