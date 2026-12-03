// expect: R0102
// rule: 04.4.30
// A cut of `Int` given as a cut of a list's range is checked to be one of its cuts.
struct Box<D: Domain>:
    a: [D]Int
fn before<D: Domain>(b: Box<D>, c: Cut<D>) -> Int = b.a[c.l!]
print(before(Box([4, 5, 6]), (0..9).r)) // <- here
