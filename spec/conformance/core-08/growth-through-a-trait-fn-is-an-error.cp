// expect: E0319
// rule: 08.2.10
// `go<T>` calls `f` through `T: Foo`, and `Box<T>`'s `f` calls `go<Box<Box<T>>>`: each level
// needs a new `go`, so the program has no finite set of instances.
trait Foo:
    fn f(self) -> Int
struct Box<T>:
    v: T
fn go<T: Foo>(x: T) -> Int = x.f() // <- here
impl Foo for Box<T>:
    fn f(self) -> Int = go(Box(v: self))
impl Foo for Int:
    fn f(self) -> Int = self
print(go(Box(v: 1)))
