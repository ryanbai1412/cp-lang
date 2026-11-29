// expect: ok, output "1 2 5 2 1"
// rule: 06.4.3
// A tuple of any arity draws its items in order through the derived `Random`, with no tuple impl in std (decision 709).
struct Q(c: Int)
impl Random for Q:
    fn gen() -> Q = Q(rand(1, 6))
let (u, v, w, s, t) = gen<(Q, Q, Q, Q, Q)>()
print(u.c, v.c, w.c, s.c, t.c)
