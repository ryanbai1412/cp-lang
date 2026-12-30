// expect: E0204
// has: "did you mean `Area`?"
// A bound on a struct whose impl names an unknown trait is that slip's, so `total(p)` says
// nothing more: one error, at the impl.
trait Area:
    fn area(self) -> Int
struct P(x: Int)
impl Aera for P:  // <- here
    fn area(self) -> Int = self.x
fn total<T: Area>(t: T) -> Int = t.area()
let p = P(1)
print(total(p))
