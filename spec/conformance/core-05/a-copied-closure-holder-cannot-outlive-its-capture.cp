// expect: E0603
// rule: 05.10.2
// A struct a call builds from a holder's closure borrows what that closure captures, so it can't
// be returned past the captured `var`.
struct H(f: Int -> Int, n: Int)
impl H:
    fn again(self) -> H = H(f, n + 1)
fn mk() -> H:
    var xs = [1, 2, 3]
    let h = H(k => k + xs.len, 0)  // <- here
    h.again()
print(mk().n)
