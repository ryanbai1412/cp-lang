// close: a local's list items nothing fixes ask for a type (check.md 4.2), not an internal error.
fn f() -> Int:
    var xs = []
//           ^^ E0806
    xs.len
print(f())
