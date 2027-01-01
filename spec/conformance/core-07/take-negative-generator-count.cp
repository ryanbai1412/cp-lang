// expect: E0902
// rule: 07.7.3
// Decision 608 requires a Len even for a lazy walk.
fn nat() -> yields Int:
    while true: yield 1
print(nat().take(-1).sum()) // <- here
