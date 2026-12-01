// expect: ok, output "1 7"
// rule: 05.6.5
// `last` has a read form and a `mut` form under one name: the read picks the
// first, `+=` the second, so there is no `last_mut`.
struct Stack:
    var xs: List<Int>
    pub fn last(self) -> lends Int = self.xs[self.xs.len - 1]
    pub fn last(mut self) -> lends mut Int = self.xs[self.xs.len - 1]
var s = Stack([5, 1])
let before = s.last()
s.last() += 6
print(before, s.last())
