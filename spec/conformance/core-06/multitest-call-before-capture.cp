// expect: E0205
// rule: 06.1.7 10.1.1
// input: "2\n6\n7\n"
// Calling through a helper must not read an unset k or the previous case's k.
@!multitest
fn fast() -> Int = k
fn stress() -> Int = fast()
print(stress()) // <- here
let k: Int = read()
