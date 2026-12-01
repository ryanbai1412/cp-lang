// expect: E0401
// rule: 05.3.7
// gap: binding kinds and `mut` re-lends (decision 757) are not implemented yet
// Without `mut`, a `lends mut` result is read: `x` is a plain copy, a `let`, and can't be assigned.
struct C:
    var a: List<Int>
    pub fn at(mut self, i: Int) -> lends mut Int = self.a[i]
var c = C([1, 2])
let x = c.at(0)
x += 1 // <- here
