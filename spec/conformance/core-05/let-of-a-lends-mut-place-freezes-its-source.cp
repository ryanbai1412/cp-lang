// expect: E0602
// rule: 05.3.7 05.7.7
// A read lend `let x = c.at(i)` freezes `c` through `x`'s last use: writing `c` before then is refused.
struct N:
    var big: List<Int>
struct C:
    var xs: List<N>
    pub fn at(mut self, i: Int) -> lends mut N:
        lend mut xs[i]
var c = C([N([2, 3])])
let n = c.at(0)
c.xs.push(N([5])) // <- here
print(n.big)
