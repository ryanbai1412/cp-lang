// expect: E0402
// rule: 05.4.1
struct Bag:
    xs: List<Int>
    fn items(mut self) -> lends mut List<Int> = xs
var b = Bag([1, 2])
reverse(b.items()) // <- here
