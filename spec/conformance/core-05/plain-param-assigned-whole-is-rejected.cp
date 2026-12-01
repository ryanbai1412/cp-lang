// expect: E0401
// rule: 05.2.3
// A plain parameter is lent: the body reads the caller's value and can't replace it.
fn reset(xs: List<Int>) -> Int:
    xs = [5] // <- here
    xs.len
print(reset([1, 2]))
