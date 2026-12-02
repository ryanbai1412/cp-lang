// expect: E0602
// rule: 05.11.1
// The call reads the passed place through its parameter and its fn writes that place (R10):
// two accesses, one a write, so it is E0602 (decision 783); a `.clone()` argument passes.
var xs = [1]
fn g() -> Int:
    xs.push(2)
    0
fn f(a: List<Int>, n: Int):
    xs.push(3)
    print(a.len + n, xs.len)
f(xs, g()) // <- here
