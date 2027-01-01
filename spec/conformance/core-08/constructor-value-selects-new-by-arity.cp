// expect: ok, output "7 3"
// rule: 08.2.5 06.1.6
struct Tag<T>(weight: Int):
    pub fn new() -> Tag<T> = Tag(7)
    pub fn new(x: Int) -> Tag<T> = Tag(x)
let empty: () -> Tag<Int> = Tag<Int>
let one: (Int) -> Tag<Int> = Tag<Int>
print(empty().weight, one(3).weight)
