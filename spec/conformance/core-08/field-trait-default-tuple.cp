// expect: ok, output "2 3 4 11"
// rule: 08.1.7
// An explicit implementation takes priority over the structural default.
trait Value:
    fn value(self) -> Int = 4
impl Value for (Int, Int):
    fn value(self) -> Int = 11
fn read_value<T: Value>(x: T) -> Int = x.value()
let p = (2, 3)
print(p.0, p.1, read_value(("a", true, 3)), read_value(p))
