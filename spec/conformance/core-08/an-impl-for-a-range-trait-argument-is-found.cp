// expect: ok, output "70 1"
// rule: 08.4.5
// `impl Tr<_..=_> for Plus` is `Plus`'s impl of `Tr` at every range type, found by the same
// lookup as its `Tr<Bool>` impl: `List<1..=9>`'s items take the first, `List<Bool>`'s the second.
trait Tr<T>:
    type Acc = T
    fn lift(self, x: T) -> Self.Acc
struct Plus
impl Tr<_..=_> for Plus:
    type Acc = Int
    fn lift(self, x) -> Int = Int(x) * 10
impl Tr<Bool> for Plus:
    type Acc = Int
    fn lift(self, x: Bool) -> Int = if x: 1 else: 0
fn first<T, M: Tr<T>>(m: M, xs: List<T>) -> M.Acc = m.lift(xs[0])
let a: List<1..=9> = [7]
let b: List<Bool> = [true]
print(first(Plus(), a), first(Plus(), b))
