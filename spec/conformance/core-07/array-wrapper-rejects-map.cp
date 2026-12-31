// expect: E0302
// rule: 07.5.11
domain V = 1..=3
fn total(a: [V]Int) -> Int = a.sum()
fn wrap(a: [V]Int) -> Int = total(a)
let a = [V] v => Int(v)
print(wrap(a.map(x => x + 1))) // <- here
