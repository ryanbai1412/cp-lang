// expect: ok, output "1099"
// A scalar var copied into a local and passed by value, closure writes the var during the call:
// the callee keeps its own value (R10: the var itself can't be lent to a call that writes it).
fn h(a: Int, f: () -> ()) -> Int:
    f()
    a
fn go() -> Int:
    var v = 1
    let w = () => v = 99
    let a = v
    h(a, w) * 1000 + v
print(go())
