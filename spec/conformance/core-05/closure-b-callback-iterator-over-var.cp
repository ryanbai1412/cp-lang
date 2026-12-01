// expect: ok, output "1\n2"
// rule: 05.10.4
// `each` may call a fn while it iterates the `var` `a`; only an argument that writes `a` is an error, at the call (R05.10.4).
fn apply(g: (Int -> ()) -> (), f: Int -> ()):
    g(f)
var a = [1, 2]
fn each(h: Int -> ()):
    for x in a:
        h(x)
apply(each, x => print(x))
