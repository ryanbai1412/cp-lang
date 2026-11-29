// expect: ok, output "0 1 | 10 11"
// rule: 08.1.13
// `impl Show for Two<P>` restates no bound, yet its fn calls `P.at` through the struct's own
// `P: Pos`: an impl is only ever of a type the struct admits.
trait Pos:
    fn at(k: Int) -> Self
impl Pos for Int:
    fn at(k: Int) -> Int = k
struct Two<P: Pos>(base: Int):
    fn first(self) -> P = P.at(self.base)
impl Show for Two<P: Show>:
    fn show(t) = "{P.at(t.base)} {P.at(t.base + 1)}"
print(Two<Int>(0), "|", Two<Int>(10))
