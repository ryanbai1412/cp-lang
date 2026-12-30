// expect: E0204
// has: "did you mean `Show`?"
// An impl of a trait that names none keeps its fns, so a call of one is typed and the slip is
// said once, not again at each call.
struct P(x: Int)
impl Shw for P:  // <- here
    fn shout(self) -> Int = self.x + 1
let p = P(1)
let y: Int = p.shout()
print(y + 1)
