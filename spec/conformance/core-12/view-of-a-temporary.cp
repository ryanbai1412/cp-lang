// expect: E0603
// rule: 07.5.10 05.7.8
// A temporary bag lives through the statement that consumes the view.
print(SortedBag.of([1, 3, 3, 7]).range(2..=7).len)
let r = SortedBag.of([1, 3, 3, 7]).range(2..=7) // <- here
print(r.len)
