// expect: ok, output "3 2"
// rule: 04.2.25
// input: "3\n"
let n: Int = read()
fn length(xs: [0..n]Int) -> Int = xs.len
fn last(xs: [0..n]Int) -> Int = xs[n - 1]
fn make() -> [0..n]Int = [0..n] i => i
let a = make()
print(length(a), last(a))
