// expect: ok, output "1"
// rule: 05.9.1
// A callee with an owned result: the caller may write what it passed.
// callee: begin
fn make(a: List<List<Int>>) -> List<Int> = a[0].clone()
// callee: end
var xs = [[1]]
let r = make(xs)
xs.push([2])
print(r.len)
