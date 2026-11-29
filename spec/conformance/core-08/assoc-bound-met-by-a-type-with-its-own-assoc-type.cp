// expect: ok, output "3"
// rule: 08.1.1
// `type Out: Steps` holds of `A`, whose own `Next` is not `Steps`' default: a bound on an
// associated type leaves the bound trait's associated types to the chosen type's impl.
trait Steps:
    type Next = Int
    fn n(self) -> Int

trait Holds:
    type Out: Steps
    fn out(self) -> Self.Out

struct A(x: Int)

impl Steps for A:
    type Next = Str
    fn n(self) -> Int = x

struct H(k: Int)

impl Holds for H:
    type Out = A
    fn out(self) -> A = A(k)

fn total<S: Holds>(s: S) -> Int = s.out().n()

print(total(H(3)))
