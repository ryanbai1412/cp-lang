// expect: E0328
// rule: 06.4.3
// engines: next
// has: "`@interactor` fn `judge` takes `sol`"
print(1)

@interactor
fn judge(sol: Interactor): // <- here
    sol.send(1)
