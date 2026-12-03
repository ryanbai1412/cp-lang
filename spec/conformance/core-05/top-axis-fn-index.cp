// expect: ok, output "3 2"
// rule: 05.11.1
// input: "2\n3 4\n"
// A fn reads a top-level array whose axis `0..n` the run decides, by index and length.
let n: 1..=5 = read()
let a: [0..n]Int = read()
fn first() -> Int: a[0]
fn count() -> Int: a.len
print(first(), count())
