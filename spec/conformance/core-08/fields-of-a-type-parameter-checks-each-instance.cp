// expect: ok, output "1\na\n2 4\n3"
// rule: 08.2.13
// engines: next
// A walk of a type parameter's fields is checked at each type a concrete call reaches it with.
struct P(n: Int, s: Str)
struct Q(a: Int, b: Int)
fn show_each<T>(x: T):
    for f in fields(x): print(f)
fn doubled<T>(x: T) -> T = T(f * 2 for f in fields(x))
fn count<T>(x: T) -> Int:
    var n = 0
    for _ in fields(x): n += 1
    n
show_each(P(1, "a"))
let d = doubled(Q(1, 2))
print("{d.a} {d.b}")
print(count((1, "b", true)))
