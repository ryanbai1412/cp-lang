// expect: ok, output "16 13"
// rule: 06.1.4
// A struct whose `new` passes on several fn-typed fields, built through a bound, links in time:
// each set argument's reads count once however many calls pass them on.
struct Act<T, F>(
    pub id: F,
    pub compose: (F, F) -> F,
    pub apply: (F, T, Int) -> T,
    pub over: Monoid<T>,
    pub commutes: Bool,
    pub replaces: ?(F -> Bool) = None,
    pub compose_in: ?((mut F, F) -> ()) = None,
):
    pub fn new(
        var id: F,
        var compose: (F, F) -> F,
        var apply: (F, T, Int) -> T,
        var over: Monoid<T>,
        commutes: Bool = false,
        var replaces: ?(F -> Bool) = None,
        var compose_in: ?((mut F, F) -> ()) = None,
    ) -> Act<T, F>:
        Act(id, compose, apply, over, commutes, replaces, compose_in)
trait Mk<T, F>:
    fn mk(self, var over: Monoid<T>, b: Bool) -> Act<T, F>
struct K
impl<T> Mk<T, T> for K:
    fn mk(self, var over: Monoid<T>, b: Bool) -> Act<T, T> where T: Zero + Add + Mul<Int>:
        if b: return Act(T.zero, (nf, of) => nf + of, (f, v, span) => v + f * span, over, true)
        Act(T.zero, (nf, of) => nf + of, (f, v, span) => v + f, over, true)
fn of<A: Mk<Int, Int>>(a: A, b: Bool) -> Act<Int, Int> = a.mk(Monoid<Int>.of(+), b)
print(of(K(), true).apply(2, 10, 3), of(K(), false).apply(3, 10, 3))
