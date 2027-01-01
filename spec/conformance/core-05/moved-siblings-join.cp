// expect: ok, output "11 11"
// rule: 05.4.4
struct Box: xs: List<Int>
struct Pair:
    var xs: List<Int>
    var ys: List<Int>
    n: Int
fn probe(var p: Pair, left: Bool) -> Int:
    if left:
        let a = Box(p.xs)
    else:
        let b = Box(p.ys)
    let saved = p.n
    p.xs = [7]
    p.ys = [8, 9]
    let filled = p
    saved + filled.n + filled.xs.len + filled.ys.len
print(probe(Pair([1], [2], 4), true), probe(Pair([1], [2], 4), false))
