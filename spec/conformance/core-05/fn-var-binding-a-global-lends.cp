// expect: E0403
// rule: 05.11.1 05.3.8
// gap: binding kinds and `mut` re-lends (decision 757) are not implemented yet
// `var xs = base` lends the top-level `base`; writing through the lent `var` is the error, and `base.clone()` is the copy.
let base = [read<Int>(), 2]
fn grow() -> Int:
    var xs = base
    xs.push(4) // <- here
    xs.len
print(grow())
