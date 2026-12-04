// expect: E0304
// has: "`chars` is a field, read without `()`"
// A field whose value is no fn is read like a getter, without `()` (R02.6.6).
let s = "abc"
for c in s.chars():  // <- here
    print(c)
