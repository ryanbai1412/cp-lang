// expect: ok, output "YES 1"
// rule: 08.1.6
// An enum derives `Ord` (variants in declaration order) and `Hash` when every field has them.
domain C = 0..3
enum Slot = Known(t: 0..=1) | Unknown(i: Int)
enum Node:
    At(c: C)
    Far
var s: HashSet<Node> = HashSet()
s.insert(Node.Far)
print(yes(Slot.Known(1) < Slot.Unknown(0)), s.len)
