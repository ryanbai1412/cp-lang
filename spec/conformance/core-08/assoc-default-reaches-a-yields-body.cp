// expect: ok, output "1 7"
// rule: 08.1.9
// A default fn that `yields` an associated type yields it as its default, and an impl that writes the type writes the fn (decision 469).
trait Src:
    type Hit = Int
    fn vals(self) -> List<Int>
    fn hits(self) -> yields lends(self) Self.Hit:
        for x in self.vals(): yield x
struct Plain(xs: List<Int>)
impl Src for Plain:
    fn vals(self) -> List<Int> = [x for x in xs]
struct Keyd(xs: List<Int>)
impl Src for Keyd:
    type Hit = (Int, Int)
    fn vals(self) -> List<Int> = [x for x in xs]
    fn hits(self) -> yields lends(self) (Int, Int):
        for i in 0..xs.len: yield (i, xs[i])
var k = 0
for (i, _) in Keyd([3, 4]).hits(): k = i
var p = 0
for x in Plain([7]).hits(): p = x
print(k, p)
