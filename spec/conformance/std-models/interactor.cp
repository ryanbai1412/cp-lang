// expect: ok, output "43\n45\n47\n49\n51"
// rule: 06.4.3
// tool: run {case}
// input: "3 5\n"
// model: Interactor
// has: "accepted the run"
// The judge sends seeded values with `send` and checks each answer `recv` reads against the
// plain formula, `2x + 1`; a mismatch rejects the run.
let n: Int = read()
for _ in 0..n:
    let x: Int = read()
    print(x * 2 + 1)

@interactor
fn judge(mut sol: Interactor):
    let (seed, n): (Int, Int) = read()
    sol.send(n)
    for i in 0..n:
        let x = seed * 7 + i
        sol.send(x)
        let got: Int = sol.recv()
        assert got == x * 2 + 1
