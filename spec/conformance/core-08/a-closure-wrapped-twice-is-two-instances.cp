// expect: ok, output "2"
// rule: 08.2.10
// `wrap` called on its own result makes two closures, one holding the other: a finite set of
// instances, so no E0319.
fn wrap(var f: Int -> Int) -> Int -> Int:
    x => f(x) + 1
let g = wrap(wrap(x => x))
print(g(0))
