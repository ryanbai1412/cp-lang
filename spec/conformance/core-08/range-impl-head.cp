// expect: ok, output "-10 9 18"
// rule: 08.4.5
// A Monoid<R> keeps R's identity. An Int monoid can still widen the same inputs.
type R = -10..=10
let empty: List<R> = []
let xs: List<R> = [9, 9]
let m = Monoid<R>.of(max)
print(empty.fold(m), xs.fold(m), xs.fold(Monoid<Int>.of(+)))
