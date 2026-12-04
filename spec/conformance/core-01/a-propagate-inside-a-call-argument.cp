// expect: ok, output "2"
// rule: 01.8.6
// `f(x?)` propagates `None` from inside a call argument.
fn f(xs: List<Int>) -> ?Int:
    var t: List<Int> = []
    t.push(xs.max()?)
    Some(t[0])
print(f([1, 2]) ?? 0)
