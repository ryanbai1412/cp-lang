// expect: E0401
// rule: R07.9.11
var vals = [3, 1, 2]
vals.map(x => x * 2).max()! += 1 // <- here
