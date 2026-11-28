// expect: E0603
// rule: 07.5.10
// engines: next
// However many views deep, a view of an unnamed temporary kept in a `let` outlives it
// (R07.5.10).
fn mk() -> List<Int> = [5, 6, 7]
let t = mk()[1..][1..].rebase // <- here
print(t.len)
