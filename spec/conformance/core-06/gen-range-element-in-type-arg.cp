// expect: ok, output "7 7 YES"
// rule: 06.4.3
// A range type is a type argument's element type as it is a `let`'s: `gen<[D]7..=7>()` draws each element.
domain Two = 0..2
let a = gen<[Two]7..=7>()
let b = gen<[0..3]1..=9>()
print(a[0], a[1], yes(b.all(x => 1 <= x and x <= 9)))
