// expect: ok, output "5"
// rule: 06.4.3
// tool: run {case}
// input: "3\n"
// has: "accepted the run"
// An `@interactor` that takes no parameters still judges: it reads the hidden test, and the
// run is accepted when both sides end.
print(5)

@interactor
fn judge():
    let n: Int = read()
    assert n == 3
