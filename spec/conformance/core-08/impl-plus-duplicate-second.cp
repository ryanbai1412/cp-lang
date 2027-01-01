// expect: E0202
// rule: 08.1.2
// The second trait is already implemented by the combined declaration.
trait A:
    fn a(self) -> Int = 1
trait B:
    fn b(self) -> Int = 2
struct S
impl A + B for S
impl B for S // <- here
