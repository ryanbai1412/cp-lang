// expect: ok, output "5"
// rule: 06.4.15
// A program's own `prefix` is the one a call reaches; a std `@word` never shadows it.
fn prefix(x: Int) -> Int: x + 1
print(prefix(4))
