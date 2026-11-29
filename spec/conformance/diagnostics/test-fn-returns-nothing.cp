// expect: E0328
// rule: 06.4.17
// engines: next
// has: "`@test` fn `t` returns `Int`"
@test
fn t() -> Int = 3 // <- here
print(1)
