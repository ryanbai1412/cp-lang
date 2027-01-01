// expect: ok, output "5 7"
// rule: 06.2.3
var f = (f: Int) -> Int => f + 1
fn outer(n: Int) -> Int = n + 2
fn use_outer() -> Int:
    var outer = (n: Int) -> Int => outer(n)
    outer(5)
print(f(4), use_outer())
