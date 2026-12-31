// expect: R0101
// rule: 07.12.9
// A read at a key the map lacks traps like any key out of range (R07.2.17).
var m: Map<Int, Int> = [:]
print(m[7]) // <- here
