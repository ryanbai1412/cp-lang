// expect: E0202
// rule: 08.4.5
// Every range type meets `Zero`, so at a range the blanket `impl<T: Zero> Tr<T> for P` and
// `impl Tr<_..=_> for P` are two impls of `Tr<1..=9>` for `P`: no bound keeps them apart.
trait Tr<T>:
    fn tag(self) -> Int
struct P
impl<T: Zero> Tr<T> for P:
    fn tag(self) -> Int = 1
impl Tr<_..=_> for P: // <- here
    fn tag(self) -> Int = 2
fn get<T, M: Tr<T>>(m: M, xs: List<T>) -> Int = m.tag()
let a: List<1..=9> = [3]
print(get(P(), a))
