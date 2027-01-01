// expect: ok, output "7 9 3"
// rule: 08.1.4
// The shaped method takes the list's element type. The trait takes other receivers
// and calls whose labels the shaped method does not accept.
struct Box<T>(value: T)
trait Pick:
    fn pick(self; fallback: Int = 3) -> Int = fallback
impl<T> Pick for Box<T>
impl Box<List<T>>:
    fn pick(self) -> lends(self) T = self.value[0]
let xs = Box([7])
print(xs.pick(), xs.pick(fallback: 9), Box(1).pick())
