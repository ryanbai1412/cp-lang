// expect: E0804
// rule: 01.8.6 02.4.7
// has: "the result of `xs.max()?` is dropped"
fn f(xs: List<Int>) -> ?Int:
    var t: List<Int> = []
    t.push(xs.max()?) // <- here
    Some(t[0])
print(f([1, 2]) ?? 0)
