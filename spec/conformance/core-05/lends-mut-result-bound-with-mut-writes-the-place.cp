// expect: ok, output "2"
// rule: 05.3.7
// `let p = mut c.at(0)` is a `mut` lend: a name for the place, so `p += 1` writes it.
struct C:
    var a: List<Int>
    pub fn at(mut self, i: Int) -> lends mut Int = self.a[i]
var c = C([1, 2])
let p = mut c.at(0)
p += 1
print(c.a[0])
