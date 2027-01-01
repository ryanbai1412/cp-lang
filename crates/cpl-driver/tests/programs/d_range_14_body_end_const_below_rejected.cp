// expect: E0902
// rule: R04.4.24
// `m` is at least 1, so `0` is never in `m..10`.
fn g(m: 1..=5) -> Int:
    let r: m..10 = 0 // <- here
    r
print(g(3))
