// expect: E0606
// has: "write `impl Add<Int> for P` to define `P + Int`"
// `P` implements `Add<P>` only, so `P + Int` has no impl: the help names the one it needs (R08.1.5).
struct P(x: Int)
impl Add<P> for P:
    fn add(self, o: P) -> P = P(x + o.x)
let a = P(1)
print((a + a).x)
print((a + 2).x)  // <- here
