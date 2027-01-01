// expect: ok, output "1 2 3\n1 2 3\n1 2 3\n4 5\n4 5"
// rule: 05.5.3 05.10.1
// A borrowed walk can keep a concrete source through a generic field.
// A fresh field on another path requires a common layout for both yields.
struct Box<S>(pub src: S)
fn wrap(xs: List<Int>) -> lends Box<List<Int>> = Box(xs)
fn walk(xs: List<Int>) -> yields lends Box<List<Int>>:
    yield wrap(xs)
    if xs.len > 1: yield wrap(xs)
fn mixed(xs: List<Int>) -> yields lends Box<List<Int>>:
    yield wrap(xs)
    yield Box([4, 5])
let xs = [1, 2, 3]
for box in walk(xs): print(box.src)
assert walk(xs).count() == 2
for box in mixed(xs): print(box.src)
print(wrap([4, 5]).src)
