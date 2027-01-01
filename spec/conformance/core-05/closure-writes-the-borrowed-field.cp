// expect: E0602
// rule: R05.8.1 R05.10.3
struct Pair(var left: List<Int>, var right: List<Int>)
struct Box(var pair: Pair)
fn local():
    var q = Box(Pair([1, 2], [3, 4]))
    let f = () => q.pair.left.push(5)
    let slice = q.pair.left[..]
    f() // <- here
    print(slice.first!)
local()
