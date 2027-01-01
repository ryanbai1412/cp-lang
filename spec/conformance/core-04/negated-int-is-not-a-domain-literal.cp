// expect: E0301
// rule: 04.2.18
domain V = 0..3
let a = [V] v => Int(v)
fn at(i: Int) -> Int = a[-i] // <- here
print(at(-2))
