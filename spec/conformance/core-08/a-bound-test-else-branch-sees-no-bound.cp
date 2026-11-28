// expect: E0203
// rule: 08.2.9
// engines: next
// `if O: Lab:` lends `O: Lab` to its own branch only: the `else` branch is checked once,
// generically, so calling `lab` there on an unbounded `O` is an error, not left to each instance.
// Next only: old cpl checks each instance, so it takes the `else` branch's call for `P`.
trait Lab:
    fn lab(self) -> Int
struct P
impl Lab for P:
    fn lab(self) -> Int = 7
fn f<O>(o: O) -> Int:
    if O: Lab:
        return o.lab()
    else:
        return o.lab() // <- here
print(f(P()))
