// expect: ok, output "0 6"
// rule: 02.6.3
// `new()` and `new(xs)` are two forms of one name whose counts never meet (R06.1.6), so `Bag()`
// takes the first and `Bag(xs)` the second; neither reads `Bag(xs)` as a conversion.
struct Bag:
    n: Int
    pub fn new() -> Bag = Bag(0)
    pub fn new(xs: List<Int>) -> Bag = Bag(xs.sum())
print(Bag().n, Bag([1, 2, 3]).n)
