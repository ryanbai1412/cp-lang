// expect: ok, output "1\na\n2 4\n3"
// rule: 08.2.13
// engines: next
// A walk of a type parameter's fields is checked once, each field meeting the field-wise bound.
struct P(n: Int, s: Str)
struct Q(a: Int, b: Int)
fn show_each<T>(x: T) where fields(T): Show:
    for f in fields(x): print("{f}")
fn doubled<T>(x: T) -> T where fields(T): Add = T(f + f for f in fields(x))
fn count<T>(x: T) -> Int:
    var n = 0
    for _ in fields(x): n += 1
    n
show_each(P(1, "a"))
let d = doubled(Q(1, 2))
print("{d.a} {d.b}")
print(count((1, "b", true)))
