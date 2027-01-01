// expect: E0608
// rule: 05.4.4
struct Box: xs: List<Int>
struct Pair:
    var xs: List<Int>
    var ys: List<Int>
    n: Int
fn probe(var p: Pair) -> Int:
    let a = Box(p.xs)
    let b = Box(p.ys)
    p.xs = [7]
    p.ys.len // <- here
print(probe(Pair([1], [2, 3], 4)))
