// expect: ok, output "1\n6\n8"
// rule: 01.7.5
// input: "2\n3\n4\n"
// `@!multitest` heading a fn divides the file at the next line that runs.
print(1)
@!multitest
fn twice(x: Int) -> Int: x * 2
let n: Int = read()
print(twice(n))
