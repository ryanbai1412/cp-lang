// expect: ok, output "b 98"
// rule: 04.2.24
// A fn naming a top-level `Char` domain reads its letters from the `domain` line, though it names no top-level value.
domain Letter = 'a'..='z'
fn one(c: Char) -> Letter = Letter(c)
let l = one('b')
print(Char(l), Int(l))
