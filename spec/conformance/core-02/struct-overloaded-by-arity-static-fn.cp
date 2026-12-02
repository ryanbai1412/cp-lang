// expect: ok, output "3 7"
// rule: 02.11.4
// A static fn read through a written arity is that struct's: `Pair<A, B>.make` is not `Pair<T>.make`.
struct Pair<T>(a: T):
    fn make(var a: T) -> Pair<T> = Pair(a)
struct Pair<A, B>(a: A, b: B):
    fn make(var a: A, var b: B) -> Pair<A, B> = Pair<A, B>(a, b)
let p = Pair<Int, Int>.make(3, 4)
print(p.a, Pair<Int>.make(7).a)
