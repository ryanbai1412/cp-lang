// expect: ok, output "1 3 3"
// engines: next
use std.bag.{SortedBag}
print(SortedBag.of([3, 1, 3]))
