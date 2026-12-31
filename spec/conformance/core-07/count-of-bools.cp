// expect: ok, output "3 2 3 6 4 1"
// rule: 07.9.4
// The default counts every element, even through generic calls.
fn size<T>(xs: Seq<T>) -> Int = xs.count()
fn twice<U>(xs: Seq<U>) -> Int = 2 * size(xs)
let b = [true, false, true]
print(b.count(), b.count(x => x), size(b), twice(b), twice(["a", "b"]), size([[true]]))
