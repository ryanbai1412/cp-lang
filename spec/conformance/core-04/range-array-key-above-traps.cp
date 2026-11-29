// expect: R0101
// rule: 04b.1.5
// input: "2\n"
// A key at the run's end, one past its last key, traps.
let a = [-3..2] k => k * 10
let k: Int = read()
print(a[k]) // <- here
