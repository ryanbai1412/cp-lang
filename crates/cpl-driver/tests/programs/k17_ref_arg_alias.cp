// expect: ok, output "304"
// R10: a call may not lend an argument its closure writes, so the callee's own value is a `.clone()`.
// The closure writes a var whose copy is passed by value to the fn that calls the closure.
fn apply(xs: List<Int>, f: () -> ()) -> Int:
    let a = xs.len
    f()
    f()
    f()
    f()
    f()
    a * 100 + xs.len + xs[0]
fn go() -> Int:
    var xs: List<Int> = [1, 2, 3]
    let grow = () => xs.push(7)
    apply(xs.clone(), grow)
print(go())
