// expect: ok, output "6"
// R10: a call may not lend an argument its closure writes, so the generator walks a `.clone()`.
// The generator is handed a closure that writes the list it was copied from (through a shared var).
fn each(xs: List<Int>, f: () -> ()) -> yields Int:
    for x in xs:
        f()
        yield x
fn go() -> Int:
    var xs: List<Int> = [1, 2, 3]
    let pop = () => xs = []
    var s = 0
    for x in each(xs.clone(), pop): s += x
    s
print(go())
