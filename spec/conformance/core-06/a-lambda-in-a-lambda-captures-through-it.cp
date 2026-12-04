// expect: ok, output "7"
// rule: 06.2.1
// A closure made inside a closure captures the enclosing fn's parameter through it.
fn f(k: Int) -> Int:
    let outer = (x: Int) => ((y: Int) => y * k)(x) + 1
    outer(3)
print(f(2))
