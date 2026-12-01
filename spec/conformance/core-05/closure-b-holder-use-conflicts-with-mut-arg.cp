// expect: E0602
// rule: 05.10.14
// Using `v` reads `turn` for the call, which overlaps the `mut turn[0]` lend.
struct View(f: Int -> Int)
impl View:
    fn bump(self, mut x: Int) -> Int = self.f(0) + x
var turn = [1, 2]
let v = View(d => turn[d])
print(v.bump(mut turn[0])) // <- here
