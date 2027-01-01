// expect: E0401
// rule: 05.4.3 06.2.3
// A lambda's plain parameter is read-only, as a fn's is.
fn go():
    var a = [1, 2]
    let f = (x: Int) => x += 1 // <- here
    f(a[0])
    print(a)
go()
