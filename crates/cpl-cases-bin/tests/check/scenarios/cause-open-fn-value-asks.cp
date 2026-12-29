// A generic fn taken as a value whose type argument nothing fixes asks for it, not an internal error (recovery prefix of ioi21p1).
use std.bag.{SortedBag}
fn f():
    var live = SortedBag.of
//             ^^^^^^^^^^^^ E0806
