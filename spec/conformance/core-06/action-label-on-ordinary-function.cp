// expect: E0310
// rule: 06.1.6
fn twice(a: Int) -> Int = a * 2
print(twice(1, act: 2)) // <- here
