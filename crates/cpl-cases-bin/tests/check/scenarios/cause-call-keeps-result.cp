// A call whose argument is in error keeps its declared result, so a later misuse of it is still said (check.md 4.3).
fn f(x: Int) -> Int = x + 1

let y = f(nope)
//        ^^^^ E0201
let z: Str = y
//           ^ E0302
print(z)
