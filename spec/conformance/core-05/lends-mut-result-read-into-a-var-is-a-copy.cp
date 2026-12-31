// expect: ok, output "6 1"
// rule: 05.3.7
// Without `mut`, a `lends mut` result of a scalar is read: `var x` gets a copy, and writing `x` leaves the place alone (decision 757).
struct C:
    var a: List<Int>
    pub fn at(mut self, i: Int) -> lends mut Int = self.a[i]
var c = C([1, 2])
var x = c.at(0)
x += 5
print(x, c.a[0])
