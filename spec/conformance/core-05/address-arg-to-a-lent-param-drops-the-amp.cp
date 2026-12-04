// expect: E0503
// rule: 05.2.3
// has: "drop the `&`"
// C's `&n` given to a lent parameter: the argument is unmarked.
fn twice(x: Int) -> Int = 2 * x
let n = 1
print(twice(&n)) // <- here
