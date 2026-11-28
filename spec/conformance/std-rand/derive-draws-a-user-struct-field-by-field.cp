// expect: ok, output "1 2 5 2"
// rule: 06.4.3
// engines: next
// A struct or record with no `Random` impl of its own draws each field by its type's `gen()`, in declaration order (decision 709).
struct Q(c: Int)
impl Random for Q:
    fn gen() -> Q = Q(rand(1, 6))
struct P(a: Q, b: Q)
let p = gen<P>()
let r = gen<(x: Q, y: Q)>()
print(p.a.c, p.b.c, r.x.c, r.y.c)
