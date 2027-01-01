// expect: ok, output "1 2 2 1"
// rule: 08.1.4
fn kind<S: Seq<T>, T>(self: S, test: T -> Bool) -> Int = 2
fn kind<S: Indexed<D, T>, D, T: Eq>(self: S, value: T) -> Int = 1
let xs = [1, 2]
let positive = (x: Int) => x > 0
print(xs.kind(1), kind(xs, positive), xs.kind(x => x == 2), kind(xs, 2))
