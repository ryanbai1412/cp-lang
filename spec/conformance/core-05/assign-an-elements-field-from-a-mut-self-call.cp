// expect: ok, output "0 0 1 2"
// rule: 05.11
// A field of an element is assigned after its right side runs, so a `mut self` call there
// ends before the cell is lent for the write.
struct Node:
    var l: ?Int
    v: Int
struct T:
    nodes: List<Node>
impl T:
    fn ins(mut self, u: ?Int, idx: Int) -> Int:
        let i = match u:
            Some(v) => v
            None => return idx
        self.nodes[i].l = self.ins(self.nodes[i].l, idx)
        return i
var t = T(nodes: [Node(l: None, v: 0), Node(l: None, v: 1), Node(l: None, v: 2)])
let r = t.ins(Some(0), 1)
let s = t.ins(Some(0), 2)
print("{r} {s} {t.nodes[0].l ?? -1} {t.nodes[1].l ?? -1}")
