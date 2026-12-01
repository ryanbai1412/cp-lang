// expect: ok, output "4"
// rule: 05.10.3
fn run() -> Int:
    var c = 0
    fn bump():
        c += 1
    fn twice():
        bump()
        bump()
    twice()
    twice()
    c
print(run())
