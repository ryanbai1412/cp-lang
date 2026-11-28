// expect: ok
// rule: 06.4.3
// tool: stress --seed 1 --cases 50
// has: "cases agree"
// An `impl Random` on a program's own generic struct draws it: `gen<Order<V>>()` is `Order<V>.gen()`.
domain V = 0..5
struct Order<W>(p: [W]W)
impl<W: Domain> Random for Order<W>:
    fn gen(fixed: Bool = false) -> Order<W>:
        var p: [W]W = [W] w => w
        if not fixed: shuffle(mut p)
        Order(p)
@gen fn input():
    let o = gen<Order<V>>()
    let q = gen<Order<V>>(fixed: true)
    assert o.p.sorted() == V.collect()
    assert V.all(v => q.p[v] == v)
    print(o.p.len)
@alt(program)
fn brute():
    let k: Int = read()
    print(k)
let k: Int = read()
print(k)
