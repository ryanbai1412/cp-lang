// expect: ok, output "7 x"
// rule: 08.2.1
// A struct's own bound met by an impl, where it is built and where its type is written.
trait Tg<T>:
    fn tag(self) -> T
impl Tg<Int> for Str:
    fn tag(self) -> Int = self.len + 6
struct Hold<T, A: Tg<T>>:
    a: A
let h: Hold<Int, Str> = Hold(a: "x")
print(h.a.tag(), h.a)
