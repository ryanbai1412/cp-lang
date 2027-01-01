// expect: E0606
// rule: 10.3.7
// A user `get -> ?T` gives `?T`, which does not print.
use std.seq.IndexGet
struct Sparse<T>:
    _xs: List<T>
    pub fn get(self, i: Int) -> lends ?T = if 0 <= i and i < _xs.len: Some(_xs[i]) else: None
impl<T> IndexGet<Int, ?T> for Sparse<T>:
    fn at(self, i: Int) -> lends ?T = self.get(i)
let s = Sparse([3])
print(s[0])  // <- here
