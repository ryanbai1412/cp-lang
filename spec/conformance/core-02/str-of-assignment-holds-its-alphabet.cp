// expect: E0902
// rule: 02.3.2
// A later `=` into a `Str of` variable is held to the alphabet as its initializer is: a
// literal with a character outside it is rejected where it is stored.
var s: Str of "01" = "01"
s = "10"
s = "102" // <- here
print(s)
