// expect: ok, output "3"
// rule: 05.6.5
// The receiver of a `mut` method and a `mut` argument take `last`'s `mut` form.
struct Rows:
    var xs: List<List<Int>>
    pub fn last(self) -> lends List<Int> = self.xs[self.xs.len - 1]
    pub fn last(mut self) -> lends mut List<Int> = self.xs[self.xs.len - 1]
fn bump(mut v: List<Int>):
    v.push(9)
var r = Rows([[1], [2]])
r.last().push(3)
bump(mut r.last())
print(r.last().len)
