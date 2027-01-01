// expect: ok, output "2 3\n4 5"
// rule: 06.1.7 10.1.1
// input: "2\n2 3\n4 5\n"
// Shadowing k does not change which binding the earlier function captured.
@!multitest
let k: Int = read()
fn first() -> Int = k
let k: Int = read()
print(first(), k)
