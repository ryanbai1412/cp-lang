// expect: ok, output "3 2"
// rule: 05.11
// A `mut` param is a lend: a local passed to one at its last read stays the caller's, so
// it is never moved, however the call is compiled.
struct Bag:
    var xs: List<Int>
fn grow(mut b: Bag) -> Int:
    b.xs.push(9)
    b.xs.len
fn keep(b: Bag) -> Int = b.xs.len
fn f() -> Int:
    var b = Bag([1, 2])
    grow(mut b)
fn g() -> Int:
    let b = Bag([4, 5])
    keep(b)
print(f(), g())
