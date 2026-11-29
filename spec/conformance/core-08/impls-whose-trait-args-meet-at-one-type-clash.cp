// expect: E0202
// rule: 08.1.2
// `Cell<Int>` with `Key<Int>` fits both impls, so the second is a duplicate.
trait Key<K>:
    fn key(self, k: K) -> Int
struct Cell<D>(v: Int)
impl<D> Key<D> for Cell<D>:
    fn key(self, k: D) -> Int = 1
impl<E> Key<Int> for Cell<E>: // <- here
    fn key(self, k: Int) -> Int = 2
