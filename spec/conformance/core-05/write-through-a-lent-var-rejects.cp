// expect: E0403
// rule: 05.3.8
// gap: binding kinds and `mut` re-lends (decision 757) are not implemented yet
// A `var` holding a lent value owns nothing, so it can't be written through; `xs.clone()` is the copy.
fn f(xs: List<Int>):
    var ys = xs
    ys.push(1) // <- here
f([1])
