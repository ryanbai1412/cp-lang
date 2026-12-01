// expect: E0401
// rule: 05.4.3
// Only a `mut` parameter is a place the callee may assign whole; a plain one is lent.
fn reset(xs: List<Int>) -> Int:
    xs = [5] // <- here
    xs.len
print(reset([1, 2]))
