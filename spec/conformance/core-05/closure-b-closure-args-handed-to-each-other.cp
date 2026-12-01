// expect: E0602
// rule: 05.10.4
// `apply` may hand `f` to `g`: `g` iterates `a` while `f` pushes to it.
fn apply(g: (Int -> ()) -> (), f: Int -> ()):
    g(f)
var a = [1, 2]
fn each(h: Int -> ()):
    for x in a:
        h(x)
apply(each, x => a.push(x)) // <- here
