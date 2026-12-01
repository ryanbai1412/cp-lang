// expect: ok, output "three\n4"
// rule: 01.7.3
// A pattern in parentheses with one element and no comma is that pattern, in an arm and in a `let`.
let x = 3
match x:
    (3) => print("three")
    _ => print("other")
let (y) = 4
print(y)
