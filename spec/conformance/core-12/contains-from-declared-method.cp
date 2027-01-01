// expect: ok, output "YES NO"
// rule: 12.4.7
// A type with its own `Contains` implementation takes `x in s`, a user struct as std's sets do.
struct Evens:
    n: Int
impl Contains<Int> for Evens:
    fn contains(self, x: Int) -> Bool = x % 2 == 0 and x < self.n
let e = Evens(10)
print(yes(4 in e), yes(5 in e))
