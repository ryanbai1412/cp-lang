// expect: ok, output "5 3\n7 3"
// rule: 04.4.28
// Any struct with a `FromInt` impl takes an `Int` where it is expected, and an `Int` beside it
// in `+` is one when its `Add` takes the struct. `Off`'s `Add<Int>` keeps its own `+`.
struct Tally(n: Int)
impl FromInt for Tally:
    fn from_int(n: Int) -> Tally = Tally(n)
impl Add for Tally:
    fn add(a, b) = Tally(a.n + b.n)
struct Off(n: Int)
impl FromInt for Off:
    fn from_int(n: Int) -> Off = Off(n * 100)
impl Add<Int> for Off:
    fn add(a, b: Int) = Off(a.n + b)
let t: Tally = 3
let u = t + 2
print(u.n, t.n)
let o: Off = 0
print((o + 7).n, (Off(1) + 2).n)
