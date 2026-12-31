// expect: R0001
// rule: 04b.1.7
domain V = 1..=4
let t = [7, 8].rekey(V(1)..V(3)) // <- here
print(t.len)
