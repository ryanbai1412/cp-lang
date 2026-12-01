// expect: E0602
// rule: 05.10.4
// The callee iterates `a` while the callback pushes to it.
fn each_with(xs: List<Int>, f: Int -> ()):
    for x in xs:
        f(x)
var a = [1, 2]
each_with(a, x => a.push(x)) // <- here
