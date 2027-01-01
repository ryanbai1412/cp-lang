// expect: ok, output "15 5 2 3 3 9"
// rule: 05.6.3
// Beside a read-only `get`, each place under `p[k]` (a `mut self` receiver, a `mut` argument, an assignment, a `push` on a field) changes the slot the `lends mut` `at` lends.
use std.seq.{IndexGet, IndexMut}
struct C:
    var n: Int
    fn bump(mut self, by: Int):
        n += by
fn inc(mut c: C):
    c.n += 10
struct Node:
    var c: C
    var kids: List<Int>
struct Arena:
    _xs: List<Node>
    pub fn get(self, i: Int) -> lends Node = _xs[i]
impl IndexGet<Int, Node> for Arena:
    fn at(self, i: Int) -> lends Node = self.get(i)
impl IndexMut<Int, Node> for Arena:
    fn at(mut self, i: Int) -> lends mut Node:
        lend mut self._xs[i]
var p = Arena([Node(C(1), [2]), Node(C(7), [])])
p[0].c.bump(4)
p[1].c.n = 2
p[1].c.n += 3
inc(mut p[0].c)
p[0].kids.push(3)
p[0].kids[0] += 1
p[1].kids.push(9)
print(p[0].c.n, p[1].c.n, p[0].kids.len, p[0].kids[0], p[0].kids[1], p[1].kids[0])
