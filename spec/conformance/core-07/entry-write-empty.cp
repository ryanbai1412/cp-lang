// expect: R0301
// rule: R07.9.11
var vals: List<Int> = []
vals.min()! += 1 // <- here
