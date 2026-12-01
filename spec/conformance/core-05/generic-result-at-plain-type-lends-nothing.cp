// expect: ok, output "3"
// rule: 05.5.3
// `T` is plain at this call, so `top` lends nothing through it and `a` is free (decision 758).
struct Acc<T>:
    var xs: List<T>
    fn top(self) -> T = self.xs[0]
var a = Acc<Int>([3])
let t = a.top()
a.xs.push(1)
print(t)
