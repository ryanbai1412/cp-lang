// expect: ok, output "0 2 2 9"
// rule: 05.9.2
// `drain` yields owned items: a fn returns what it keeps from its own local, with no `.clone()`.
fn firsts(var rows: List<?List<Int>>) -> List<List<Int>>:
    var acc: List<?List<Int>> = []
    for r in rows.drain(): acc.push(r)
    [x! for x in acc.drain()]
fn last(xs: List<List<Int>>) -> List<Int>:
    var c = xs.clone()
    var best: List<Int> = []
    for x in c.drain(): best = x
    best
var rows: List<?List<Int>> = [Some([1]), Some([2, 3])]
let got = firsts(rows.take())
print(rows.len, got.len, got[1].len, last([[4], [9]])[0])
