// expect: R0101
// rule: 04b.1.5
// input: "-4\n"
// A key one below the run's low end traps as any key outside the keys does.
let a = [-3..2] k => k * 10
let k: Int = read()
print(a[k]) // <- here
