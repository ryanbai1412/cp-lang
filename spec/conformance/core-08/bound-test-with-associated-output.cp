// expect: ok, output "1 0 1"
// rule: 08.2.9 08.1.9
// The bound omits the associated type. Its only written argument still selects the impl.
trait Select<T>:
    type Out
    fn get(self) -> Self.Out
struct D
impl Select<Int> for D:
    type Out = Int
    fn get(self) -> Int = 1
fn pick<M, T>(m: M, t: T) -> Int = if M: Select<T>: 1 else: 0
print(pick(D(), 1), pick(D(), false), pick(D(), 2))
