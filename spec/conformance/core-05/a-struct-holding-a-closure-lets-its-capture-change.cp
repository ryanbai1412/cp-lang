// expect: ok, output "5"
// rule: 05.10.14
// A struct holding a closure uses the closure's captures at each use, as if calling it, so the
// captured `var` may change between uses.
struct H(f: Int -> Int, n: Int)
impl H:
    fn again(self) -> H = H(f, n + 1)
fn go() -> Int:
    var xs = [1, 2, 3]
    let h = H(k => k + xs.len, 0)
    let g = h.again()
    xs.push(4)
    g.f(1) + h.n
print(go())
