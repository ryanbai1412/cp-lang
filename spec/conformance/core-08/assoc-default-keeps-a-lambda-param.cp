// expect: ok, output "2"
// rule: 08.1.9
// A trait's default fn taking a lambda still calls it when the trait has a defaulted associated type (decision 469).
trait Src:
    type Hit = Int
    fn vals(self) -> List<Int>
    fn cnt(self, p: Int -> Bool) -> Int:
        var n = 0
        for x in self.vals():
            if p(x): n += 1
        n
struct Plain(xs: List<Int>)
impl Src for Plain:
    fn vals(self) -> List<Int> = [x for x in xs]
print(Plain([1, 5, 7]).cnt(x => x > 2))
