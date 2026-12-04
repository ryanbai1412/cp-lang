// expect: E0501
// rule: 08.4.5
// `_..=_` stands for every range type only as an impl's whole type or one whole trait argument:
// nested in an argument, it is refused.
trait Tr<T>:
    fn tag(self) -> Int
struct P
impl Tr<List<_..=_>> for P: // <- here
    fn tag(self) -> Int = 2
print(1)
