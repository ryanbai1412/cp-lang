// expect: ok, output "2 3 1\n2 3 4"
// rule: 05.3.6 05.3.7
// Without `mut`, `let x = c.at(i)` of a place holding storage is a read lend of that place, held through `x`'s last use: no copy (decision 757).
struct N:
    var l: Int
    var big: List<Int>
struct C:
    var xs: List<N>
    pub fn at(mut self, i: Int) -> lends mut N:
        lend mut xs[i]
var c = C([N(1, [2, 3])])
let n = c.at(0)
print(n.big, n.l)
c.xs[0].big.push(4)
print(c.xs[0].big)
