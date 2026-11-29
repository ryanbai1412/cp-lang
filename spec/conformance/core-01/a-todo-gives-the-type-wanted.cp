// expect: ok, output "2\n7"
// rule: 01.6.7
// `todo` traps where it is reached and gives no value, so it is whatever type is wanted.
fn t(n: Int) -> Int:
    if n > 0: return n
    let x: Int = todo
    x
fn g(u: ?Int) -> Int:
    let y = u ?? return 7
    y
print(t(2))
print(g(None))
