// expect: ok, output "14"
// rule: 05.10.4
// A nested fn captures the fn parameter `f` and calls it.
fn apply_all(xs: List<Int>, f: Int -> Int) -> Int:
    var s = 0
    fn go(i: Int):
        if i == xs.len:
            return
        s += f(xs[i])
        go(i + 1)
    go(0)
    s
print(apply_all([1, 2, 3], x => x * x))
