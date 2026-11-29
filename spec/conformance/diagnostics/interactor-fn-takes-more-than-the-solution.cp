// expect: E0328
// rule: 06.4.3
// engines: next
// has: "`@interactor` fn `judge` takes `k`"
print(1)

@interactor
fn judge(mut sol: Interactor, k: Int): // <- here
    sol.send(k)
