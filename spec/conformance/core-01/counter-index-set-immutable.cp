// expect: E0401
// rule: 01.6.4 05.6.3
let counts: Counter<Int> = Counter()
counts[1] += 1 // <- here
