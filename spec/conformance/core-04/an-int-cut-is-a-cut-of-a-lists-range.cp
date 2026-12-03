// expect: ok, output "5"
// rule: 04.4.30
// An integer range's cut before `x` is `x`, so a cut of `Int` goes where a cut of a list's
// range is wanted, as an `Int` goes where its position is.
struct Box<D: Domain>:
    a: [D]Int
fn before<D: Domain>(b: Box<D>, c: Cut<D>) -> Int = b.a[c.l!]
let b = Box([4, 5, 6])
print(before(b, (0..2).r))
