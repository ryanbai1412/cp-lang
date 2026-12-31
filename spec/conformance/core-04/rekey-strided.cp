// expect: R0001
// rule: 04b.1.7
let t = [7, 8].rekey(1..5 by 2) // <- here
print(t.len)
