// expect: ok, output "1\n4\n6"
// rule: 06.5.1
// input: "2\n3\n5\n"
// A closure written in a test case's code captures that case's bindings.
print(1)
@!multitest
let n: Int = read()
let add = (x: Int) => x + n
print(add(1))
