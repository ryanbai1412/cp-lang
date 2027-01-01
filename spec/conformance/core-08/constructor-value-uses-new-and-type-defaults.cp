// expect: ok, output "7 4"
// rule: 08.2.5 02.6.3
struct Tag<T>(v: T, weight: Int):
    pub fn new(v: T) -> lends Tag<T> = Tag(v, 7)
struct EntryPair<T, U = Int>(a: T, b: U)
let mk = Tag<Int>
let pair = EntryPair<Bool>
print(mk(8).weight, pair(true, 4).b)
