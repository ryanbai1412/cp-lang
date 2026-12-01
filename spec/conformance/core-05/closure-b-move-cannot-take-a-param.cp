// expect: E0603
// rule: 05.10.15
// gap: move closures (decision 768) are not implemented yet
// `xs` is the caller's value, lent for this call; `move` can't take it. Clone it first.
fn keep(xs: List<Int>) -> (() -> Int):
    move () => xs.len // <- here
