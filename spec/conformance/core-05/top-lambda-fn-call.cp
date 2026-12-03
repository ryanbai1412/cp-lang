// expect: ok, output "1 0"
// rule: 05.11.1
// input: "3\n"
// A fn calls a lambda a top-level `let` holds.
let n: 1..=5 = read()
let small = (p: Int) => p < n - 1
fn count(x: Int) -> Int = Int(small(x))
print(count(1), count(2))
