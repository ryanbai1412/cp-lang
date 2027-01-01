// expect: ok, output "6 6 3 3 60"
// rule: 05.2.2 05.7.6
// A literal and a later push can both seed a list with an owned result.
fn keep():
    var a = [1, 2, 3]
    var b = [5, 6, 7]
    let first = b[..2].clone()
    let second = b[..2].clone()
    b[1] = 60
    var literal = [first]
    var pushed = []
    pushed.push(second)
    for w in a.windows(2):
        literal.push(w)
        pushed.push(w)
    print(literal[0].last!, pushed[0].last!, literal[2].last!, pushed[2].last!, b[1])
    a.push(4)
keep()
