// expect: ok, output "3 7"
// engines: next
// A step copies by value, its vertex and arc too.
use std.graph.{Visit}
let v: Visit<Int, Int> = Visit.Enter(3, Some(7))
match v.clone():
    Enter(x, via) => print(x, via ?? -1)
    Exit(x, _) => print("exit", x)
    Again(u, a) => print("again", u, a)
