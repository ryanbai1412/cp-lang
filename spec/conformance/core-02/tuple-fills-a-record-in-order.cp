// expect: ok, output "1 5\n7 5\nYES"
// rule: 02.5.2
// A tuple where a record of as many fields is wanted fills them in order (decision 116),
// through an optional too.
fn f() -> (a: Int, b: Int, dist2: Int):
    let (x, y) = (1, 2)
    return (x, y, 5)
fn ends(xs: List<Int>) -> ?(lo: Int, hi: Int):
    if xs.len == 0: return None
    Some((xs[0], xs[xs.len - 1]))
let r = f()
print(r.a, r.dist2)
let p: (u: Int, v: Int) = (3, 4)
print(p.u + p.v, ends([1, 2, 5])!.hi)
print(yes(r == (1, 2, 5)))
