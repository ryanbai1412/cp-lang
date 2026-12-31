// expect: ok, output "5 7"
// rule: 05.3.6 05.3.7
// In a fn, `let x = c.at(i)` reads the place in place, and the source is free again after `x`'s last use.
struct N:
    var l: Int
    var big: List<Int>
struct C:
    var xs: List<N>
    pub fn at(mut self, i: Int) -> lends mut N:
        lend mut xs[i]
fn f(mut c: C) -> Int:
    let n = c.at(0)
    let s = n.l + n.big.len
    c.xs[0].big = [7]
    s
var c = C([N(3, [1, 2])])
print(f(mut c), c.xs[0].big)
