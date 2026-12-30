// expect: E0201
// rule: 01.6.6
// A hole in an `assert`'s message is an expression the checker checks, though it runs only
// when the assert fails.
let n = 3
assert n < 5, "n is {nope}" // <- here
print(n)
