// expect: ok, output "3\n4 5 6"
// rule: 06.4.3
// input: "3\n"
// A `@check` reads the output with `read_output`, typed by its argument or by the binding, as
// `read` is (lib/random-stress Checkers); a plain run leaves the checker alone.
let n: 1..=5 = read()
print(n)
print([n + 1, n + 2, n + 3])

@check
fn ok() -> Bool:
    let n: 1..=5 = read()
    let k = read_output<Int>()
    let a: [0..3]Int = read_output()
    k == n and a[2] == n + 3
