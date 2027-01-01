// expect: E0806
// has: "cannot infer the result type of `all`"
// has: "annotate the result type"
// lacks: "M.Fold"
// A user-defined operator has no unwritten function parameters to default.
use std.algebra.{Op, Monoid}
struct KeepLeft()
impl<T: Zero + Clone> Op<T> for KeepLeft:
    type Fold = T
    fn op(self, a: T, b: T) -> T = a.clone()
    fn folds(self) -> Monoid<T> = Monoid(T.zero, (a, b) => a.clone())
    fn lift(self, var x: T) -> T = x
var w = Window(KeepLeft())
assert w.all == None // <- here
