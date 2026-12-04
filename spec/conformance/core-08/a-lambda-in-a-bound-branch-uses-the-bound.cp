// expect: ok, output "11 5"
// rule: 08.2.9
// A closure written under `if T: Bound` is made only where the bound holds and uses it.
trait Twice:
    fn twice(self) -> Int
struct A: x: Int
struct B: x: Int
impl Twice for A:
    fn twice(self) -> Int = self.x * 2
fn kind<T>(v: T, k: Int) -> Int:
    if T: Twice:
        let g = (y: Int) => y + v.twice()
        return g(k)
    return k
print(kind(A(3), 5), kind(B(3), 5))
