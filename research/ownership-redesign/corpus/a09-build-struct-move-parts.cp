// expect: ok
// idiom: A9
struct P:
    xs: List<Int>
    name: Str
fn mk() -> P:
    let xs = [1, 2]
    let s = "a"
    P(xs, s)
print(mk().xs)
