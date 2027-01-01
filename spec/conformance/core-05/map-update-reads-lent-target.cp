// expect: E0602
// rule: 05.10.3
// has: "a closure"
var hs: Map<Int, Int> = Map()
hs.update(0, -1, v => v + hs.len) // <- here
