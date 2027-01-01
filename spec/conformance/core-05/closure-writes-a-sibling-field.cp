// expect: ok, output "1 3\n1 3"
// rule: R05.8.1 R05.10.3
struct Pair(var left: List<Int>, var right: List<Int>)
struct Box(var pair: Pair)
var p = Box(Pair([1, 2], [3, 4]))
fn write():
    p.pair.right.push(5)
fn relay():
    write()
let held = p.pair.left[..]
relay()
print(held.first!, p.pair.right.len)
fn local():
    var q = Box(Pair([1, 2], [3, 4]))
    let f = () => q.pair.right.push(5)
    let slice = q.pair.left[..]
    f()
    print(slice.first!, q.pair.right.len)
local()
