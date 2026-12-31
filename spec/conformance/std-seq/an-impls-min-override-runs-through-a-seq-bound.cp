// expect: ok, output "-7 -7 27 27"
// rule: 08.1.4
// engines: next
// An impl's `reduce` overrides the `Seq` default for its type, and generic code with a `Seq`
// bound calls the override; a type without one gets the default (spec 07, R08.1.4). `min` is a
// free fn over `hits()` since it answers `?Self.Hit` (R07.9.8), so `reduce` stands in for it.
struct Low(n: Int)
impl Seq<Int> for Low:
    fn iter(self) -> yields Int:
        for i in 0..self.n: yield 10 - i
    fn reduce(self, f: (Int, Int) -> Int) -> ?Int = Some(-7)
struct Plain(n: Int)
impl Seq<Int> for Plain:
    fn iter(self) -> yields Int:
        for i in 0..self.n: yield 10 - i
fn total<S: Seq<Int>>(s: S) -> Int = s.reduce((a, b) => a + b) ?? 99
print(Low(3).reduce((a, b) => a + b) ?? 99, total(Low(3)), total(Plain(3)), Plain(3).reduce((a, b) => a + b) ?? 99)
