// expect: ok, output "-10\n1 1"
// rule: 08.1.9
// A struct arg reaches `new`'s bound args: an explicit range `R` stays a range through `M: Op<T>`, and `A: Tags<M.Fold, F>` gives `F` (decision 456).
use std.algebra.{Op, Monoid}
trait Tags<T, F>:
    fn tag(self, x: T) -> F
struct Add()
impl<T: Clone> Tags<T, T> for Add:
    fn tag(self, x: T) -> T = x.clone()
struct Pairs()
impl<T: Clone> Tags<T, (T, T)> for Pairs:
    fn tag(self, x: T) -> (T, T) = (x.clone(), x.clone())
struct NoTags()
impl<T> Tags<T, Int> for NoTags:
    fn tag(self, x: T) -> Int = 0
struct Tree<T, F = Int>(m: Monoid<T>):
    t: List<T>
    tags: List<F>
    sums: Bool
    pub fn new<M: Op<T>, A: Tags<M.Fold, F>>(
        op: M,
        a: ?List<T> = None,
        act: A = NoTags(),
    ) -> lends Tree<M.Fold, F> where T: Clone:
        let m = op.folds()
        let xs = if let v = a: [op.lift(x) for x in v] else: [m.id]
        Tree<M.Fold, F>(m, xs, [act.tag(x) for x in xs], false)
    @get pub fn all(self) -> T = t.fold(m)
type R = -10..=10
print(Tree<R>(max).all)
print(Tree(+, [1, 2], act: Pairs()).tags[0])
