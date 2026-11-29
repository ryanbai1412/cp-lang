// expect: ok, output "4"
// rule: 06.1.6 11.2.3
// A program's own `fn gen(x)` shadows every form std's view gives `gen`, `gen(x)` and
// `gen<T>()` alike, so no count of it clashes with std's (decision 728).
fn gen(x: Int) -> Int = x + 1
print(gen(3))
