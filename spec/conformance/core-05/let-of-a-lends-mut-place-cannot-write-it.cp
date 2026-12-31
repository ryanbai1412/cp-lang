// expect: E0403
// rule: 05.3.7
// Without `mut`, `let x = c.at(i)` reads the place: writing through `x` is refused, `let x = mut c.at(i)` writes it.
struct N:
    var big: List<Int>
struct C:
    var xs: List<N>
    pub fn at(mut self, i: Int) -> lends mut N:
        lend mut xs[i]
var c = C([N([2, 3])])
let n = c.at(0)
n.big.push(4) // <- here
print(c.xs[0].big)
