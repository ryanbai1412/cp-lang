// expect: ok, output "3 YES 6"
// rule: 01.10.1
// engines: next
// A `use` slice names a `@free_form` method of a trait the module declares `pub` as it names
// the module's fns, beside the trait itself or alone, and the plain call is the method call.
// Next only: the frozen cpl reads std.seq's folds as free fns.
use std.seq.{Seq, sum, all}
print(sum([1, 2]), yes(all([1], x => x > 0)), sum(x * 2 for x in 0..3))
