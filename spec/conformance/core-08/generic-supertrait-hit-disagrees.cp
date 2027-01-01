// expect: E0606
// rule: 08.1.1
// has: "impl Seq"
// The element is fixed by S's bound. Seq defaults its hit to T, while Keyed needs Entry<K, T>.
struct Wrapped<S>(s: S)
impl Seq<T> for Wrapped<S: Indexed<K, T>>:
    fn iter(self) -> yields T:
        for x in s: yield x
impl Keyed<K, T> for Wrapped<S: Indexed<K, T>>: // <- here
    fn items(self) -> yields (K, T):
        for (i, x) in s.items: yield (i, x)
print(Wrapped([1]).sum())
