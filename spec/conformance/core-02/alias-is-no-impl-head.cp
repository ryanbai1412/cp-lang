// expect: E0501
// rule: 02.6.2
// An alias is the type it names everywhere, so an impl for it would be every `[W]W`'s: declare a struct.
domain V = 0..3
type Order<W> = [W]W
trait Pick:
    fn pick() -> Self
impl<W: Domain> Pick for Order<W>: // <- here
    fn pick() -> Order<W> = [W] w => w
print(1)
