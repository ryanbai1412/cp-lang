// expect: ok, output "2 2 YES"
// rule: 06.4.3
// A type's own `Random` impl replaces the row its declaration registers (decision 702); a domain
// with none draws a position.
enum Color = Red | Green | Blue
impl Random for Color:
    fn gen() -> Color = Blue
domain V = 0..5
let c = gen<Color>()
let t: (Color, V) = gen()
print(c.ord, t.0.ord, yes(t.1.ord < 5))
