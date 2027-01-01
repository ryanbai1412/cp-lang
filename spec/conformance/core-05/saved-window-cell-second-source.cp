// expect: E0602
// rule: 05.5.3 05.7.6
fn keep():
    var a = [1, 2, 3]
    var xs = [a[..2]]
    var b = [6, 7, 8]
    for w in b.windows(2):
        xs[0] = w
    b.push(4) // <- here
    print(xs[0].first!)
keep()
