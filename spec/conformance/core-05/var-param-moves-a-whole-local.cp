// expect: E0608
// rule: 05.2.2
fn keep(var a: List<Int>) -> Int = a.len
fn f() -> Int:
    var xs = [1, 2]
    let n = keep(xs)
    n + xs.len  // <- here
print(f())
