// expect: ok, output "11 22 22"
// rule: R08.1.4 R05.10.17
trait Build<P>:
    type Out = P
    fn make<T>(self, v: T) -> (T -> Int) = x => 11
struct A(x: Int)
struct B(x: Int)
impl Build<Bool> for A
impl Build<Bool> for B:
    fn make<T>(self, v: T) -> (T -> Int) = x => 22
fn go<S: Build<Bool>>(s: S) -> Int:
    let f = s.make(7)
    f(3)
print(go(A(1)), go(B(1)), B(1).make(7)(3))
