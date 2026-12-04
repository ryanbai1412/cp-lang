// expect: ok, output "10 3"
// rule: 11.2.3
// A nested fn named as a `@free_form` std method (`count`) calls itself, not the method on its
// first argument; a lambda bound by `let` does too.
let xs = [1, 2, 3]
fn outer() -> Int:
    var total = 0
    fn count(v: Int, d: Int):
        total += d
        for w in xs if w == v + 1: count(w, d + 1)
    count(0, 1)
    total
let sum = (k: Int) -> Int => if k == 0: 0 else: 1 + sum(k - 1)
print(outer(), sum(3))
