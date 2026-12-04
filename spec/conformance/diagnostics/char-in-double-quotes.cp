// expect: E0302
// has: "a character is written in single quotes: `'a'`"
// `"a"` is a string; a `Char` is written `'a'`, as in C++.
let c: Char = "a"  // <- here
print(c)
