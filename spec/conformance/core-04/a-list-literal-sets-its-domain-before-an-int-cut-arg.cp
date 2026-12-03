// expect: ok, output "3"
// rule: 04.8.10
// A list literal sets a generic `D` once its call is checked, so an `Int` cut given to the
// result can't make `D` the `Int` domain: it did, and `SegTree(+, [..]).right_while((0..0).r,
// ..)` built an empty tree.
struct Box<D: Domain>:
    a: [D]Int
fn count_of<D: Domain>(b: Box<D>, c: Cut<D>) -> Int = D.count
print(count_of(Box([5, 6, 7]), (0..1).r))
