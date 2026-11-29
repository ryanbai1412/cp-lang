// expect: ok, output "2 1 5"
// rule: 08.1.1
// `Target<V>` is met by its impls, not by a `= self` default: a vertex `V` is its own target,
// a record with a `to: V` field leads to it, and so does an `Int`.
use std.graph.{Target}
domain V = 0..3
fn lead<A: Target<V>>(a: A) -> V = a.to
fn lead_int<A: Target<Int>>(a: A) -> Int = a.to
print(lead(V(2)), lead((to: V(1), w: 7)), lead_int(5))
