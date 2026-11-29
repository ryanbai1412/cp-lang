// expect: E0606
// rule: 08.2.1
// has: "`T` does not implement `One`"
// lacks: "`` does not implement"
// `convolve`'s `where T: One` and its default `over: Semiring(+, *)` both ask the caller's `T`
// for `One`; the call that lacks it gets one error, naming `T`.
use std.ntt.{convolve}
fn f<T: Add + Sub + Mul + Zero + Ord + Clone + Div>(a: List<T>) -> List<T> = convolve(a, a) // <- here
print(f([1, 2]))
