// expect: E0403
// rule: 05.2.3
// A plain parameter is lent for reading, so growing it needs `mut` or `var`.
fn grow(xs: List<Int>) -> Int:
    xs.push(1) // <- here
    xs.len
print(grow([1, 2]))
