// expect: ok, output "4 9"
// rule: 05.10.14
// A struct holding a closure reads the captured `var` at each call, so writing the variable
// between uses is fine, and the next call sees the new value.
struct H:
    f: Int -> Int
    var n: Int
fn go() -> Int:
    var xs = [1, 2, 3]
    let h = H(k => k + xs.len, 0)
    let a = h.f(1)
    xs.push(4)
    xs.push(5)
    print(a, h.f(4))
    0
let _ = go()
