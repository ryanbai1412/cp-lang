// expect: E0606
// rule: 08.1.1
// An impl gives each member its trait has no default for: `Hop`'s impl of `Target` leaves out
// `to`.
trait Target<V>:
    @get fn to(self) -> V
    fn w(self) -> Int = 0
struct Hop:
    x: Int
impl Target<Int> for Hop:  // <- here
    fn w(self) -> Int = 1
print(Hop(x: 1).w())
