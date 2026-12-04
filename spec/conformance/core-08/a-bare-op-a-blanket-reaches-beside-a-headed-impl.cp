// expect: ok, output "1 2 3"
// rule: 08.1.9
// A bare `max` meets `Tag` through the blanket impl, so it stays its own item; a `Monoid<Int>`
// still takes its own written impl, and a struct of your own its own.
use std.algebra.{FromOp}
trait Tag<T>:
    fn tag(self) -> Int
impl<T, M: FromOp<T>> Tag<T> for M:
    fn tag(self) -> Int = 1
impl Tag<Int> for Monoid<Int>:
    fn tag(self) -> Int = 2
struct Mine
impl Tag<Int> for Mine:
    fn tag(self) -> Int = 3
fn get<T, M: Tag<T>>(m: M, xs: List<T>) -> Int = m.tag()
print(get(max, [1]), get(Monoid<Int>.of(+), [1]), get(Mine(), [1]))
