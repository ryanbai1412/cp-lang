// expect: ok
// idiom: A12
struct Acc<T: Add>:
    v: List<T>
    fn top(self) -> T = v[0] + v[0]
    fn grow(mut self):
        let t = self.top()
        v.push(t)
var a = Acc([1])
a.grow()
print(a.v)
