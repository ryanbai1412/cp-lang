// expect: E0602
// rule: 05.3.7 05.7.7
// In a fn body too, `q` re-lends `p` mutably, so reading `p` before `q`'s last use is refused (decision 757).
fn g() -> Int:
    var a = [1, 2]
    let p = mut a[0]
    let q = mut p
    print(p) // <- here
    q += 1
    a[0]
print(g())
