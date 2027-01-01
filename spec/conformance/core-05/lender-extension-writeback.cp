// expect: ok, output "3 2 1 3 1"
// rule: 05.6.3 05.6.5
// Calling an extension by name holds the loan through the call and runs its tail once.
struct Bag:
    xs: List<Int>
    var first: Int
    var visits: Int
    fn items(self) -> lends List<Int> = xs
    fn items(mut self) -> lends mut List<Int>:
        visits += 1
        lend mut xs
        first = xs[0]
var b = Bag([1, 2, 3], 0, 0)
reverse(mut b.items())
print(b.xs, b.first, b.visits)
