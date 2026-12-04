// expect: E0202
// rule: 08.4.5
// A trait argument `Int` fits a range type in a lookup, so the two impls would both fit
// `Tr<1..=9>`.
trait Tr<T>:
    fn tag(self) -> Int
struct X
impl Tr<Int> for X:
    fn tag(self) -> Int = 1
impl Tr<_..=_> for X: // <- here
    fn tag(self) -> Int = 2
print(1)
