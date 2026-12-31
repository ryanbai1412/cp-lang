// expect: ok, output "11\n8\n10"
// rule: 07.5.11
// A wrapper bounded by Indexed can forward its input to another indexed reader.
use std.seq.{Indexed}
domain V = 0..3
let a: [V]Int = [3, 1, 4]
fn tot<D: Domain>(x: Indexed<D, Int>) -> Int:
    var s = 0
    for v in x: s += v
    s
fn via<S: Indexed<V, Int>>(self: S) -> Int = tot(self)
print(a.map(x => x + 1).via())
print(a.via())
print(a.map(x => x * 2).map(x => x - 2).via())
