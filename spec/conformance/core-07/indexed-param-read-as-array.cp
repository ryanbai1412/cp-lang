// expect: E0302
// rule: 07.5.11
// Even a helper using only iteration asks for stored cells when it declares an array.
domain V = 0..3
fn total(a: [V]Int) -> Int = a.sum()
let a: [V]Int = [1, 2, 3]
print(total(a))
print(total(a.map(x => x))) // <- here
