// expect: ok, output "3 6 1"
// rule: R05.5.3
// `map`/`filter` in a fn keep the closure in the view they return, not a lend of what it captures: a capture is read at each call (R05.10.3), so `s.push` between making and walking is fine.
fn h() -> Int:
    var s = [1, 2]
    let m = (0..2).map(i => s[i])
    s.push(3)
    m.sum()
fn k() -> Int:
    var s = [1, 2]
    let t = (0..2).map(i => s[i]).sum()
    s.push(3)
    t + s.len
fn c() -> Int:
    let s = [5, 3, 2]
    (0..3).filter(i => s[i] > 3).count()
print(h(), k(), c())
