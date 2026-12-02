// expect: ok, output "2\n3"
// rule: 05.11.1
// A clone is the caller's own list, so the call that writes `g` touches it only once.
var g = [1, 2]
fn f(xs: List<Int>) -> Int:
    g.push(3)
    xs.len
print(f(g.clone()))
print(g.len)
