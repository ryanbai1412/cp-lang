// expect: ok, output "3 9\n2 4"
// rule: 02.4.2
// A `while let` or `if let` name moved out each round is bound again before every read: the
// lowered loop once carried the match out through a flag, so the next round read a moved name.
fn drain(var q: List<[2]Int>) -> List<[2]Int>:
    var out = List<[2]Int>()
    while let x = q.pop():
        out.push(x)
    out
fn keep(xs: List<?[2]Int>) -> List<[2]Int>:
    var out = List<[2]Int>()
    for o in xs:
        if let x = o.clone():
            out.push(x)
    out
let a = drain([[1, 2], [3, 4], [5, 4]])
print(a.len, a[0][0] + a[0][1])
let b = keep([Some([1, 1]), None, Some([1, 1])])
print(b.len, b[0][0] + b[1][1] + 2)
