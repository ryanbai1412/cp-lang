// expect: ok, output "4 0"
// rule: 07.5.10
// `??` on a call's fresh optional moves its payload into the binding: no view of a temporary.
fn mk(n: Int) -> ?List<Int>:
    if n < 0: return None
    var xs: List<Int> = []
    for i in 0..n: xs.push(i)
    Some(xs)
fn f(n: Int) -> Int:
    let ord = mk(n) ?? []
    ord.len
print("{f(4)} {f(-1)}")
