// expect: E0203
// rule: 12.4.3 12.13.1
// has: "[1, 2, 3].filter(x => x > 1).count()"
print([1, 2, 3].filter(x => x > 1).len) // <- here
