// expect: ok, output "3 2 3"
// rule: R05.5.3
// A walked element of a type parameter is lent for its turn: storing it past the turn takes a
// `.clone()`, which needs `T: Clone` (R05.9.2).
use std.seq.{Seq}
fn last_of<S: Seq<T>, T: Clone>(s: S) -> ?T:
    var prev: ?T = None
    for x in s: prev = Some(x.clone())
    prev
let xs = [[1], [2, 3]]
print(last_of([1, 2, 3])!, last_of(xs)!.len, xs.len + 1)
