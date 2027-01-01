// expect: ok, output "3 9 8 3"
// rule: 06.4.3
struct Point(x: Int)
impl Random for Point:
    fn gen(x: Int = 3) -> Point = Point(x)
fn draw<T: Random>() -> T = gen<T>()
print(gen<Point>().x, gen<Point>(x: 9).x, Point.gen(x: 8).x, draw<Point>().x)
