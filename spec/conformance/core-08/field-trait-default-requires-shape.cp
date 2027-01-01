// expect: ok, output "16 0 0 0 0"
// rule: 08.1.7
// The bound, conditional and default body all use the required field.
// Named structs need an explicit impl even when the field matches.
trait Square:
    @get fn w(self) -> Int
    fn area(self) -> Int = self.w * self.w
struct Named:
    w: Int
fn measure<T>(x: T) -> Int:
    if T: Square:
        return x.area()
    0
print(measure((w: 4, h: 9)), measure((h: 3)), measure((w: "no")), measure((4, 9)), measure(Named(4)))
