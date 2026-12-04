// expect: ok, output "1"
// input: "3\n"
// rule: 04.2.25
// A parameter can be an array over a range with run-time ends.
let n: 1..=5 = read()
fn f(xs: [0..n]1..=n) -> Int = Int(xs[0])
print(f([0..n] _ => 1))
