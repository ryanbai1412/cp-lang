// expect: ok, output "20\n50"
// rule: 05.10.14
// The live segment-tree formula: `v` keeps a closure over `turn`, and `turn` is written between uses.
struct View(f: Int -> Int)
impl View:
    fn at(self, i: Int) -> Int = self.f(i)
var turn = [1, 2, 3]
let v = View(d => turn[d] * 10)
print(v.at(1))
turn[1] = 5
print(v.at(1))
