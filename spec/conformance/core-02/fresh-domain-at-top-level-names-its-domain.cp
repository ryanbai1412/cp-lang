// expect: ok, output "3 2"
// rule: 02.5.5
// A top-level `let (domain C, comp) = e` names `C` for the whole program: the items above
// and below it, and `fn`s whose signatures use it, read the same domain.
let (domain C, comp) = compress([30, 10, 20])
fn rank(c: C) -> Int:
    Int(c)
print(C.count, rank(C(2)))
