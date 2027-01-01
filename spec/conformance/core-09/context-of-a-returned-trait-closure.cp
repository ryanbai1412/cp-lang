// expect: ok, output "7 11\n8 12"
// rule: R09.1.3 R09.1.4 R05.10.17
trait Maker:
    fn make(self) -> (Int -> Int) uses io = x => x + io.base
struct A
struct B
impl Maker for A
impl Maker for B:
    fn make(self) -> (Int -> Int) uses io = x => x + 4 + io.base
fn run<T: Maker>(m: T) -> Int uses io:
    let f = m.make()
    f(7)
print(run(A()), run(B()))
with io(base: 1):
    print(run(A()), run(B()))
