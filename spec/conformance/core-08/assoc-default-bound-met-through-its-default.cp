// expect: ok, output "3"
// rule: 08.1.9
// engines: next
// A bounded associated default whose value meets the trait through a blanket impl over `Self`
// is met: the bound that comes back to itself holds, and `cut`'s default body takes `Cut` as
// its default `Wrap<Self, T>` (decision 724).
trait Walk<T>:
    type Cut: Walk<T> = Wrap<Self, T>
    fn get(self) -> T
    fn cut(var self) -> Self.Cut = Wrap(self)
struct Wrap<S, T>(src: S)
impl Walk<T> for Wrap<S: Walk<T>, T>:
    fn get(self) -> T = src.get()
struct One(x: Int)
impl Walk<Int> for One:
    fn get(self) -> Int = x
print(One(3).cut().get())
