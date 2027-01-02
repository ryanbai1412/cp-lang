// expect: ok, output "7 10"
// rule: 03.2.9
struct Node(children: List<Node>, f: Int -> Int)
impl Node:
    fn apply(self, x: Int) -> Int = self.f(x)
let tree = Node([Node([], x => x * 2)], x => x + 2)
print(tree.apply(5), tree.children[0].apply(5))
