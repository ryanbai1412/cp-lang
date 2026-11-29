// expect: ok, output "2 3\n2\n2 3"
// rule: 05.5.3
// A temporary is read once, so that read is its last: an element read out of it moves out,
// as it does from an owned binding at its last read, and is no view of the temporary.
fn mk() -> List<List<Int>> = [[1], [2, 3]]
fn g() -> List<Int> = mk()[1]
print(g())
print(mk()[1][0])
let h = mk()[1]
print(h)
