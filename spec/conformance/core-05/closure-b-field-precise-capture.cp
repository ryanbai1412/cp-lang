// expect: ok, output "1 2 0"
// rule: 05.10.3
// The key reads `self.key` while the sort writes `self.order`: different fields, no conflict.
struct P:
    key: List<Int>
    var order: List<Int>
impl P:
    fn arrange(mut self):
        self.order.sort(by: i => self.key[i])
var p = P([30, 10, 20], [0, 1, 2])
p.arrange()
print(p.order)
