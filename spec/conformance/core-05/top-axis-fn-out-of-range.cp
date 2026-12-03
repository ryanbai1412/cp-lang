// expect: R0101
// rule: 05.11.1
// input: "2\n3 4\n"
// A fn indexing a top-level array with a run-time axis checks the index against that axis.
let n: 1..=5 = read()
let a: [0..n]Int = read()
fn at(i: Int) -> Int: a[i]  // <- here
print(at(2))
