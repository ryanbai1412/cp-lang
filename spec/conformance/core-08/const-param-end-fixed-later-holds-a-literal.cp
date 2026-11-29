// expect: ok, output "3 0"
// rule: R08.2.4
// `W(0)` before `P` is known: the literal is held to `0..P` once a later use fixes `P`, in a body and at the top level.
struct W<const P: Int>(v: 0..P):
    fn zeros(n: Int) -> List<W<P>>:
        var out = List.filled(n, W(0))
        out
    fn one() -> W<P>:
        var r = W(0)
        r
let xs = W<7>.zeros(3)
let a = W(0)
let b: W<7> = a
print(xs.len, b.v)
