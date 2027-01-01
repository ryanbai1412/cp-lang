// expect: E0310
// rule: 06.4.3
// A bound only exposes the trait's parameters, even when an implementation adds a default.
struct Point(x: Int)
impl Random for Point:
    fn gen(x: Int = 3) -> Point = Point(x)
fn draw<T: Random>() -> T = gen<T>(x: 9) // <- here
print(draw<Point>().x)
