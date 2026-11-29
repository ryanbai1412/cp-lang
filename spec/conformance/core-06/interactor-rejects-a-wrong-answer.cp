// expect: R0401
// rule: 06.4.3
// tool: run {case}
// input: "3\n"
// has: "rejected the run"
// The interactor rejects a wrong answer by failing an `assert`: the run traps on its line.
let n: Int = read()
print(n + 2)

@interactor
fn judge(mut sol: Interactor):
    sol.send(4)
    let got: Int = sol.recv()
    assert got == 5 // <- here
