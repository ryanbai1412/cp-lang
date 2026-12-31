// expect: ok, output "13"
// rule: 05.3.7 05.7.7
// A `mut` re-lend names the same place: writes through `q`, then through `p` after `q`'s last use, both land in `a[1]` (decision 757).
fn f() -> Int:
    var a = [1, 2]
    let p = mut a[1]
    let q = mut p
    q += 10
    p += 1
    a[1]
print(f())
