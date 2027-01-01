// expect: ok, output "10 6\n6 7"
// rule: 06.1.7 10.1.1
// input: "2\n6\n7\n"
// A case can read and replace outer state. Holding a function before k
// is initialized is fine as long as the call comes after the read.
var previous = 10
@!multitest
fn last() -> Int = previous
fn value() -> Int = k
fn invoke(f: () -> Int) -> Int = f()
let saved = value
let k: Int = read()
print(last(), invoke(saved))
previous = k
