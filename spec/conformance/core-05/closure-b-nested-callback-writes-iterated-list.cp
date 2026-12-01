// expect: E0602
// rule: 05.10.4
fn each_with(xs: List<Int>, f: Int -> ()):
    for x in xs:
        f(x)
fn twice(g: () -> ()):
    g()
    g()
var a = [1, 2]
twice(() => each_with(a, x => a.push(x))) // <- here
