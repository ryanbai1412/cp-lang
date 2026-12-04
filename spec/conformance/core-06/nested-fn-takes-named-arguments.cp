// expect: ok, output "14 5 9"
// rule: 06.1.5
// A nested fn is a fn: a call may name its parameters, as with a top-level one.
fn outer(x: Int):
    fn add(a: Int, b: Int, top: Int) -> Int = a + b * top
    let r = add(x, 2, top: 6)
    let s = add(a: 1, b: 2, top: 2)
    let t = add(top: 3, b: 2, a: x + 1)
    print(r, s, t)
outer(2)
