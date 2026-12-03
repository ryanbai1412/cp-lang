// expect: ok, output "3 6"
// input: "3\n1 2 3\n"
// rule: 10.2.11
// `read(gen: f)` reads as `read()` does in a run; `f` only draws the value for `cpl stress`.
let n: 1..=5 = read()
domain I = 0..n
fn rising() -> [I]1..=100 = [i.ord + 1 for i in I]
let a: [I]1..=100 = read(gen: rising)
print(n, a.sum())
