// expect: ok, output "2"
// rule: 05.3.6 05.3.8
// `var ys = xs` on a lent parameter is a lent `var` (decision 757): reading it is fine.
fn f(xs: List<Int>) -> Int:
    var ys = xs
    ys.len
print(f([1, 2]))
