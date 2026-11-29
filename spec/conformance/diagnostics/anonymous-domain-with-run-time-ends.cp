// expect: E0302
// rule: 04.4.30
// engines: next
// input: "2 1 2 3"
// has: "`Array<a range with run-time ends, Int>`"
// An end that is neither a literal nor a name is known only to the run, and the message says so.
fn f(x: Int) -> Int = x + 1
let n = read<1..=5>()
let b = read<[0..f(n)]Int>()
let s: Bool = b // <- here
print(s)
