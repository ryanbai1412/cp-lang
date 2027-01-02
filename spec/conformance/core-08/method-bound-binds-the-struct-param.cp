// expect: ok, output "0 3 3 b"
// rule: 08.3
// A bound `S: Indexed<K, T>` binds the names it uses from what `S` is, in a free fn and in a
// static method alike, the struct's own `T` included.
fn first_key<S: Indexed<E, R>, E: Domain, R>(xs: S) -> ?E = xs.keys.first
struct Box<T: Ord>:
    n: Int
    src: List<T>
    fn new<S: Indexed<K, T>, K>(s: S) -> lends Box<T>:
        let src = [s.nth(i) for i in 0..s.len]
        Box(src.len, src)
    fn of<S: Indexed<K, T>, K>(s: S) -> lends Box<T> = Box.new(s)
let abc = "abc"
let b = Box(abc)
let xs = [5, 6, 7]
let c = Box.of(xs)
print(first_key([5, 6])!, b.n, c.n, b.src[1])
