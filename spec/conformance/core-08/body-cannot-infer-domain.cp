// expect: E0606
// rule: 08.2.14
// A sibling method's table gives no bound to a method with a plain receiver.
struct G<V>(value: V):
    fn lookup(self, a: [V]Int) -> Int = a[value]
    fn size(self) -> Int = V.count // <- here
