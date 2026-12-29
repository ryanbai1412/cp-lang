// A lambda passed to a method of an error takes its unwritten parameters as that error: nothing more is said (check.md 4.3).
let t = nope
//      ^^^^ E0201
fn works() -> Bool:
    t.up(finish: (s, v) => s + v) == 0
