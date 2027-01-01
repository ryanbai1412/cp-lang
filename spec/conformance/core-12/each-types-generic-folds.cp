// expect: ok, output "bb bb 3"
// rule: 12.4
// A struct whose `Seq.iter` yields its elements gives a generic fold those elements, not the struct's own type (R12.4.1).
use std.seq.{Seq, max}
struct W(n: Int)
impl Seq<Str> for W:
    fn iter(self) -> yields lends Str:
        yield "a"
        yield "bb"
let w = W(1)
print(w.max(by: s => s.len)!, max(w, by: s => s.len)!, w.sum(of: s => s.len))
