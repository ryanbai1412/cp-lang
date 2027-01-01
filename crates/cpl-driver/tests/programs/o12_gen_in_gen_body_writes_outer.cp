// expect: E0602
// has: "`xs` is lent to the loop"
// Inner generator is passed the walked local as an argument; inner body writes it.
fn dbl(xs: List<Int>) -> yields Int:
    for x in xs:
        yield x
        yield x
fn go() -> Int:
    var xs: List<Int> = [1, 2]
    var n = 0
    for a in dbl(xs):
        n += a
        if n < 30: xs.push(a)  // <- here
    n * 100 + xs.len
print(go())
