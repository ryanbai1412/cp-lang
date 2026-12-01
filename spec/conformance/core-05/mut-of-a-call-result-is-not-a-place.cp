// expect: E0302
// rule: 05.3.3
// `mut` lends a place: a call's result is a value, not a variable, field, element or slice.
fn grow(mut xs: List<Int>): xs.push(1)
fn fresh() -> List<Int> = [1]
grow(mut fresh()) // <- here
