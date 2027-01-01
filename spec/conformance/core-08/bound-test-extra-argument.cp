// expect: E0303
// rule: 08.2.9
// has: "`Pick` takes 1 type argument, found 2"
trait Pick<T>
struct D
impl Pick<Int> for D
fn pick<M, T>(m: M, t: T) -> Int = if M: Pick<T, T>: 1 else: 0  // <- here
print(pick(D(), 1))
