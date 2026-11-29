// expect: E0606
// rule: 08.2.1
// A struct's own bound is checked where a value of it is built: `Str` is no `Tg<Int>`.
trait Tg<T>:
    fn tag(self) -> T
struct Hold<T, A: Tg<T>>:
    a: A
fn make() -> Int:
    let h = Hold<Int, Str>(a: "x")  // <- here
    0
print(make())
