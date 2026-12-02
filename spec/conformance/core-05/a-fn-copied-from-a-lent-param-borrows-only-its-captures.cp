// expect: ok, output "12"
// rule: 05.10.2
// A fn value copied out of a lent parameter borrows what its closure captures, which outlives
// the call, not the parameter: returning a struct built from it needs no `lends`.
struct H:
    f: Int -> Int
    var n: Int
impl H:
    fn again(mut self) -> H:
        let out = H(f, n + 1)
        n = 10
        out
var h = H(k => k * 2, 0)
let g = h.again()
print(g.f(5) + g.n + h.n - 9)
