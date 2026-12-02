// expect: ok, output "5"
// rule: 05.7.11 02.1.2
// A struct built only as the receiver of a read method lends `xs` for the call, so `xs` is
// still there after it.
struct B(n: Int, d: List<Int>):
    fn m(self) -> Int = self.n + self.d.len
fn f() -> Int:
    var xs = List<Int>()
    xs.push(7)
    let k = B(3, xs).m()
    return k + xs.len
print(f())
