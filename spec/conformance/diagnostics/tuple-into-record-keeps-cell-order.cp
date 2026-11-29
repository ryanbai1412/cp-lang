// expect: E0302
// rule: 02.5.2
// engines: next
// A tuple fills a record's fields in order, so cells of swapped types are rejected.
fn g() -> (a: Int, b: Str) = ("x", 2)  // <- here
print(g().a)
