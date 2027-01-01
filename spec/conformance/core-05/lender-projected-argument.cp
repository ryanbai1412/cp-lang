// expect: ok, output "8 2 3 4 3"
// rule: 05.6.3 05.6.5
// The call lends the node once per write, including a mut argument.
struct Node:
    var xs: List<Int>
struct Pool:
    var nodes: List<Node>
    var visits: Int
    fn slot(mut self) -> lends mut Node:
        visits += 1
        lend mut nodes[0]
fn first(mut x: List<Int>):
    x[0] = 8
var p = Pool([Node([1, 2])], 0)
first(mut p.slot().xs)
p.slot().xs.push(3)
p.slot().xs.push(4)
print(p.nodes[0].xs, p.visits)
