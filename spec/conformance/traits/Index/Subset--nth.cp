// expect: ok, output "0 2"
// engines: next
use std.subset.{Subset}
domain B = 0..3
print(Subset<B>.nth(5).items.map(b => Int(b)).collect())
