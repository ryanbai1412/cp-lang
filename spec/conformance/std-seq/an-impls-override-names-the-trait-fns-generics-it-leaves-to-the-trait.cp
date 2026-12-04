// expect: E0204
// rule: 08.1.2
// An impl's fn reads the trait fn's own generics as its own, in order: `sum` leaves `of`'s
// type to `Seq`'s, `Int -> U`, and declares no `U`, so nothing in it is that type.
struct Hundred(n: Int)
impl Seq<Int> for Hundred:
    fn iter(self) -> yields Int:
        for i in 0..self.n: yield 1
    fn sum(self, of = x => x) -> Int: // <- here
        0
print(Hundred(3).sum())
