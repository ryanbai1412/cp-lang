// expect: ok, output "2 3\n7 3"
// rule: 05.7.6 05.8.1
struct Pair(var left: List<Int>, var right: List<Int>)
fn keep(replace: Bool):
    var a = [1, 2, 3]
    var pair = Pair([5, 6, 7], [8, 9])
    var xs = [a[..2]]
    if replace:
        for w in pair.left.windows(2):
            xs[0] = w
    pair.right.push(10)
    print(xs[0].last!, pair.right.len)
    pair.left.push(11)
keep(false)
keep(true)
