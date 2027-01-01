// expect: R0102 (checked)
// rule: 07.4.5
// input: "3\n"
domain V = 1..=3
let a: [V]Int = [V] v => 10 * Int(v)
let k = read<Int>()
print(a.nth(k)) // <- here
