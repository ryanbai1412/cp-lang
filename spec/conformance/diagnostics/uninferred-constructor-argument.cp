// expect: E0806
// has: "cannot infer the type argument `V` for `Slot`"
// has: "`Slot<K, V>`"
struct Slot<K: Copy, V>:
    key: K
    value: ?V
    fn new(key: K) -> Slot<K, V> = Slot<K, V>(key, None)
let slot = Slot(7) // <- here
