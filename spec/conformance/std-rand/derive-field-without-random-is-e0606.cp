// expect: E0606
// rule: 06.4.3
// engines: next
// has: "field `names: List<Int>`"
// A struct gets no derived `Random` when a field's type has none, and the error names that field (decision 709).
struct Q(c: Int)
impl Random for Q:
    fn gen() -> Q = Q(rand(1, 6))
struct S(a: Q, names: List<Int>)
let s = gen<S>() // <- here
print(s.a.c)
