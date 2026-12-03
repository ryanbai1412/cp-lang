// expect: ok, output "6\n8"
// rule: 01.7.5
// input: "2\n3\n4\n"
// `@!multitest` heading a `use` still divides the file there: the count is read once and the
// lines below run per test case.
@!multitest
use std.prefix.Prefix
let n: Int = read()
print(n * 2)
