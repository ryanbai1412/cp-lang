// expect: ok, output "6 15"
// rule: 08.1.2
// One substitution makes neither `Cell<D>` with `Key<D>` nor `Cell<D>` with `Key<Wrap<D>>` the
// other: `D` would have to be `Wrap<D>`. The two impls never meet, so both stand.
trait Key<K>:
    fn key(self, k: K) -> Int
struct Cell<D>(v: Int)
struct Wrap<D>(d: D)
impl<D> Key<Wrap<D>> for Cell<D>:
    fn key(self, k: Wrap<D>) -> Int = self.v + 10
impl<D> Key<D> for Cell<D>:
    fn key(self, k: D) -> Int = self.v + 1
fn get<K, S: Key<K>>(s: S, k: K) -> Int = s.key(k)
let c = Cell<Int>(5)
print(get(c, 3), get(c, Wrap<Int>(3)))
