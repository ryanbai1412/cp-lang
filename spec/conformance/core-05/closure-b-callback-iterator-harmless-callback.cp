// expect: ok, output "1\n2"
// rule: 05.10.4
// A closure taking a fn is fine when the closure handed to it doesn't touch what it iterates.
fn apply(g: (Int -> ()) -> (), f: Int -> ()):
    g(f)
let a = [1, 2]
fn each(h: Int -> ()):
    for x in a:
        h(x)
apply(each, x => print(x))
