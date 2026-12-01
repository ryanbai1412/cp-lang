// expect: E0302
// rule: 07.5.11
// A body that returns its `[K]T` parameter as a `[K]T` needs the array, so a map is refused.
domain V = 0..3
fn first_two(a: [V]Int) -> lends [V]Int = a[V(0)..V(2)]
let a: [V]Int = [1, 2, 3]
print(first_two(a).sum())
print(first_two(a.map(x => x)).sum()) // <- here
