// expect: R0201 (checked)
// rule: 02.3.2
// `+=` into a `Str(len: ..)` variable is held to the length range as a range type's store is:
// growing past the upper end traps where it is stored.
var s: Str(len: 1..=3) = "a"
s += "b"
print(s)
s += "cd" // <- here
print(s)
