// expect: ok, output "6 3 9 4 YES"
// rule: 05.6.3
// Indexing lends a Node. A separate get can return a scalar or an optional value.
use std.seq.{IndexGet, IndexMut}
struct Node:
    var n: Int
struct Pool:
    _xs: List<Node>
    pub fn get(self, i: Int) -> Int = _xs[i].n
impl IndexGet<Int, Node> for Pool:
    fn at(self, i: Int) -> lends Node = self._xs[i]
impl IndexMut<Int, Node> for Pool:
    fn at(mut self, i: Int) -> lends mut Node:
        lend mut self._xs[i]
struct Sparse<T>:
    _xs: List<T>
    pub fn get(self, i: Int) -> lends ?T = if 0 <= i and i < _xs.len: Some(_xs[i]) else: None
impl<T> IndexGet<Int, ?T> for Sparse<T>:
    fn at(self, i: Int) -> lends ?T = self.get(i)
var p = Pool([Node(5), Node(2)])
p[0].n += 1
let a: Int = p[0].n
let s = Sparse([3, 7, 9])
let b = s[0] ?? -1
print(a, b, s[2] ?? 0, p.get(1) + p.get(1), yes(s[5] == None))
