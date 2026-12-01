// expect: E0403
// rule: 05.6.5
// A read param takes `last`'s read form; a write needs its `mut` form, which a read param
// cannot lend.
struct Stack:
    var xs: List<Int>
    pub fn last(self) -> lends Int = self.xs[self.xs.len - 1]
    pub fn last(mut self) -> lends mut Int = self.xs[self.xs.len - 1]
fn top(s: Stack) -> Int = s.last()
fn bump(s: Stack):
    s.last() += 1  // <- here
print(top(Stack([4, 2])))
