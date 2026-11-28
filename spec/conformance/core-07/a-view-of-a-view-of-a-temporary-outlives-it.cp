// expect: E0603
// rule: 07.5.10 05.7.8
// engines: next
// A view cut from a view of an unnamed temporary still views it, so a `let` keeping it outlives
// its source (R07.5.10). Name the source, or copy with `List(...)`.
fn mk() -> List<Int> = [5, 6, 7]
let t = mk()[1..].rebase // <- here
print(t.len)
