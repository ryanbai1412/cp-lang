// expect: ok, output "YES"
struct Box<T, F = Int>:
    x: ?T
    pub fn empty() -> Box<T, F> = Box<T, F>(None)
    pub fn same(self) -> lends Box<T, F> = self
let t = Box<Int, Int>.empty().same()
let u: Box<Int, Int> = t
print(yes(u.x == None))
