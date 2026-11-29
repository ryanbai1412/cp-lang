// expect: E0606
// rule: 08.2.1
// A struct's own bound is checked where its type is written in a body.
trait Tg<T>:
    fn tag(self) -> T
struct Hold<T, A: Tg<T>>:
    a: A
fn empty() -> Int:
    let h: ?Hold<Int, Str> = None  // <- here
    0
print(empty())
