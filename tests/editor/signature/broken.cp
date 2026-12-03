struct P(x: Int)
fn pick<T>(xs: List<T>, at: Int) -> T = xs[at]
fn h(xs: List<Int>, q: Q) -> Int:
    let a = P(‸1)
    let b = pick(xs, ‸2)
    let c = q.go(1, ‸3)
    let d = pick(xs,
        ‸4
    let e = pick(xs, 1)‸5
    pick(‸6
// expect 1: struct P(x: Int) @ x: Int
// expect 2: fn pick<T>(xs: List<T>, at: Int) -> T @ at: Int
// expect 3: nothing
// expect 4: fn pick<T>(xs: List<T>, at: Int) -> T @ at: Int
// expect 5: nothing
// expect 6: fn pick<T>(xs: List<T>, at: Int) -> T @ xs: List<T>
// expect-diags: E0603@57..63, E0204@87..88, E0303@110..113, E0303@126..136, E0101@175..176, E0101@221..222
