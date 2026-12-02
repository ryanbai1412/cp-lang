// expect: E0603
// rule: 05.7.7
// A walked temporary lives for the loop body, no longer: its item cannot outlive the loop.
struct Both(a: List<List<Int>>)
impl Both:
    fn each(self) -> yields lends List<Int>:
        for r in self.a: yield r
var last = [0]
for r in Both([[1], [2]]).each():
    last = r // <- here
print(last)
