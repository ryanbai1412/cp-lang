// expect: R0201
// rule: 06.4.1
// Even a later element that the body never reads must fit the bound at this call.
fn size(n: 1..=9, a: List<1..=n>) -> Int = a.len
print(size(3, [1, 2, 4]))  // <- here
