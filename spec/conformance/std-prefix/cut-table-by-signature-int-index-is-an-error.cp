// expect: E0320
// rule: 07.1.6
// has: "a position and a cut are both `Int`"
// User-defined indexing by position and by cut has the same ambiguity as Prefix.
use std.seq.IndexGet
struct Counts:
    p: List<Int>
    fn cut(self, k: Int) -> Int = self.p[k]
impl IndexGet<Int, Int> for Counts:
    fn at(self, i: Int) -> lends Int = self.p[i + 1]
impl IndexGet<Cut<Int>, Int> for Counts:
    fn at(self, c: Cut<Int>) -> lends Int = self.p[c.ord]
let t = Counts([0, 3, 4])
print(t[1]) // <- here
