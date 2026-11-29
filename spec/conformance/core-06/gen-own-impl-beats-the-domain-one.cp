// expect: ok, output "2 2 YES"
// rule: 06.4.3
// A type's own `Random` impl beats std's impl for every domain (R08.1.9); a domain with none draws a position.
enum Color = Red | Green | Blue
impl Random for Color:
    fn gen() -> Color = Blue
domain V = 0..5
let c = gen<Color>()
let t: (Color, V) = gen()
print(c.ord, t.0.ord, yes(t.1.ord < 5))
