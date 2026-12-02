// expect: E0602
// rule: 05.5.3
// `T` is `List<Int>` here, so `top` lends `a` while `t` lives.
struct Acc<T>:
    var xs: List<T>
    fn top(self) -> lends T = self.xs[0]
var a = Acc<List<Int>>([[3]])
let t = a.top()
a.xs.push([1]) // <- here
print(t.len)
