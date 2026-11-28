// expect: E0606
// rule: 08.2.1
// A struct's bound by a `= self` getter trait is met only by an impl: `Str` has no
// `Tagged<Int>`, so `Hold<Int, Str>` is refused (decision 714).
trait Tagged<T>:
    @get fn tag(self) -> T = self
struct Hold<T, A: Tagged<T>>:
    a: A
let h: Hold<Int, Str> = Hold(a: "x")  // <- here
