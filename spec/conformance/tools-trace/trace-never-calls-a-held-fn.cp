// expect: ok, output "3 0 2"
// rule: trace.9
// A trace shows no value that holds a fn, so tracing a map view or a struct holding a closure
// never calls it: the traced run counts the same calls as the plain one.
var calls = 0
fn f(x: Int) -> Int:
    calls += 1
    x * 10

struct Step:
    by: Int -> Int
    k: Int

let m = [1, 2, 3, 4].map(f)
let s = Step(f, 2)
print(m.drop(1).len, calls, s.k)
