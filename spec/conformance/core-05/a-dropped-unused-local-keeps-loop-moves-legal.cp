// expect: ok, output "5"
// rule: 05.2.2
// `sorted`'s default `by:` leaves an unused local in `f`. Link drops it and renumbers the rest, and
// `t`, a fresh binding on each turn, still moves into `ys[i]` inside the loop.
fn f(a: List<Int>, n: Int) -> Int:
    var xs = a
    var ys: List<List<Int>> = List.filled(n, [])
    for i in 0..n:
        let t = ys[i].sorted()
        ys[i] = t
    xs.len + ys.len
print(f([2, 1], 3))
