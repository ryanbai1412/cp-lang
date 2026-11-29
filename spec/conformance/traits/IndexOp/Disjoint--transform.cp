// expect: ok, output "loop"
// engines: next
use std.ntt.{Disjoint, IndexOp, Transform}
fn walked<O: IndexOp>(o: O) -> Str = match o.transform:
    Transform.Loop => "loop"
    _ => "transform"
print(walked(Disjoint()))
