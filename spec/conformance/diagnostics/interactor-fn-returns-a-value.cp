// expect: E0328
// rule: 06.4.3
// engines: next
// has: "`@interactor` fn `judge` returns `Int`"
print(1)

@interactor
fn judge() -> Int = 3 // <- here
