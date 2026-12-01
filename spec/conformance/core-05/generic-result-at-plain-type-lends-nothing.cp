// expect: ok, output "3"
// rule: 05.5.3
// `top` lends `self`, but a plain value carries no lend, so `a` is free (decisions 763, 766).
struct Acc<T>:
    var xs: List<T>
    fn top(self) -> lends T = self.xs[0]
var a = Acc<Int>([3])
let t = a.top()
a.xs.push(1)
print(t)
