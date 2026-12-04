// expect: E0402
// rule: 05.2.3
// has: "`x` is not a `mut` parameter, so its argument is not marked `mut`"
// Only a `mut` parameter's argument is marked `mut`; a plain one is lent.
fn twice(x: Int) -> Int = 2 * x
var n = 1
print(twice(mut n)) // <- here
