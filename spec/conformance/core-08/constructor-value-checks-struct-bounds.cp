// expect: E0606
// rule: 08.2.1 08.2.5
// A struct's own bound is checked when its constructor is named: `Str` is no `Tg<Int>`.
trait Tg<T>:
    fn tag(self) -> T
struct Hold<T, A: Tg<T>>:
    a: A
fn make() -> Int:
    let h = Hold<Int, Str>  // <- here
    0
print(make())
