// expect: E0301
// rule: 04b.1.5
// Each call's table is over a run of its own: a key of one does not index the other.
let a = [4, 5, 6].rekey(10..13)
let b = [7, 8].rekey(10..12)
for k in a.keys: print(b[k]) // <- here
