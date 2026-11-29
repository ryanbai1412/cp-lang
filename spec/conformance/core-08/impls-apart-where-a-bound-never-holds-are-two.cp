// expect: ok, output "1 9 0"
// rule: 08.1.2
// `Pick<T>` for `T: Tag` and `Pick<?T>` meet only at a `?T` with `Tag`, and no impl the
// program sees gives `?_` `Tag`: no type takes both, so both stand.
trait Tag:
    fn tag(self) -> Int
impl Tag for Int:
    fn tag(self) -> Int = 1
trait Pick<T>:
    fn pick(self, x: T) -> Int
struct P(k: Int)
impl<T: Tag> Pick<T> for P:
    fn pick(self, x: T) -> Int = x.tag()
impl<T> Pick<?T> for P:
    fn pick(self, x: ?T) -> Int = if x == None: 0 else: 9
fn get<K, S: Pick<K>>(s: S, k: K) -> Int = s.pick(k)
let n: ?Int = None
print(get(P(0), 5), get(P(0), Some(5)), get(P(0), n))
