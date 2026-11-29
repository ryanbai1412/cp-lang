// expect: E0202
// rule: 08.1.2
// The two `Pick` impls were apart only because no type `?_` had `Tag`. The impl that gives it
// makes them meet, so the clash is reported there, not at either `Pick` impl.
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
impl<T> Tag for ?T: // <- here
    fn tag(self) -> Int = 2
fn get<K, S: Pick<K>>(s: S, k: K) -> Int = s.pick(k)
let n: ?Int = None
print(get(P(0), 5), get(P(0), Some(5)), get(P(0), n))
