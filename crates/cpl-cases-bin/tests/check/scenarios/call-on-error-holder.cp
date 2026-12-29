// A call on a value holding an error leaves what it does not fix that error's, and nothing more is said (check.md 4.3).
var heavier = Fenwick<Nope, Int>.new()
//                    ^^^^ E0204
fn above(k: Int) -> Int:
    let lo = heavier.first_ge(k)!.l!
    k
