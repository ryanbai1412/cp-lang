// expect: R0001
// input: "3\n"
// rule: 04.2.25 04.8.10
let n: 1..=5 = read()
fn length(xs: [0..n]Int) -> Int = xs.len
print(length([0..2] i => i)) // <- here
