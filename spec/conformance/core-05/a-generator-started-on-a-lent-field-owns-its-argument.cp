// expect: ok, output "1 2 3 1 2 3"
// rule: 05.3.5 05.10.16
struct Chain:
    at: List<Int>
    fn walk(self) -> yields Int:
        for x in at: yield x
struct Hull:
    up: Chain
    fn iter(self) -> yields Int:
        let top = up.walk().collect()
        for x in top: yield x
    fn all(self) -> List<Int>:
        var out: List<Int> = []
        for x in self.iter(): out.push(x)
        out
var h = Hull(Chain([1, 2, 3]))
let v = h.all()
let c = h.iter().collect()
print(v, c)
