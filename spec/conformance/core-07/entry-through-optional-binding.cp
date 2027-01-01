// expect: E0602
// rule: R07.9.11
fn f() -> Int:
    var a = [4, 8]
    let maybe = a.max()
    let best = maybe!
    a[1] = 3 // <- here
    return best.key
print(f())
