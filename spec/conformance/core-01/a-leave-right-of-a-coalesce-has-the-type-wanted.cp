// expect: ok, output "3\n4\n9\n6\n0"
// rule: 01.7.6
// A leave never gives a value, so `u ?? return` is the `Int` a `let` wants, as is an arm that leaves.
fn walk(u: ?Int, mut out: List<Int>):
    let i = u ?? return
    out.push(i)
fn sum(xs: List<?Int>) -> Int:
    var s = 0
    for x in xs:
        let v = x ?? continue
        if v > 100:
            let w = x ?? break
            s += w
        s += v
    s
fn pick(c: Bool) -> Int:
    let v = if c: 5 else: return 9
    v + 1
fn twice(u: ?Int) -> Int:
    let k = match u:
        Some(a) => a
        None => return 0
    k * 2
var out = List<Int>()
walk(Some(3), mut out)
walk(None, mut out)
print(out[0])
print(sum([Some(1), None, Some(3)]))
print(pick(false))
print(pick(true))
print(twice(None))
