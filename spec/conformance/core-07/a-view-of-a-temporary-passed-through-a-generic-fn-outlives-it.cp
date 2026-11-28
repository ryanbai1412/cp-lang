// expect: E0603
// rule: 07.5.10 05.2.2
// engines: next
// A temporary passed through a generic fn moves into its result, which is still a temporary: a
// view of a view of it, kept in a `let`, outlives it (R07.5.10).
fn id<S>(x: S) -> S = x
fn mk() -> List<Int> = [5, 6, 7]
let t = id(mk())[1..].rebase // <- here
print(t.len)
