// expect: R0401
// rule: 01.6.6
// rule: 09.3.7
// tool: run {case}
// input: "9\n"
// has: "n must be small: 9 of 5"
// A failed `assert`'s message is built from its holes when it fails, on every backend.
let n: Int = read()
assert n < 5, "n must be small: {n} of {5}" // <- here
print(n)
