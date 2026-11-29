// expect: ok, output "3 2 6"
// rule: R02.11.4
// `P<A, B, C>.make(..)` calls the three-parameter `P`'s static fn: the count of type arguments picks the struct, at top level and in a fn body.
struct P<A, B>(a: A, b: B):
    fn make(a: A, b: B) -> P<A, B> = P(a, b)
struct P<A, B, C>(a: A, b: B, c: C):
    fn make(a: A, b: B, c: C) -> P<A, B, C> = P<A, B, C>(a, b, c)
    fn total(self) -> Int = 3
fn inside() -> Int:
    let q = P<Int, Int, Int>(1, 2, 3)
    let r = P<Int, Int, Int>.make(1, 2, 3)
    q.total() + r.total()
let x = P<Int, Int, Int>(1, 2, 3)
let y = P<Int, Int>.make(1, 2)
print(x.total(), y.b, inside())
