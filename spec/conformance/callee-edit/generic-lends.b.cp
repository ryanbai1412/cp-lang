// expect: E0602
// rule: 05.9.1
// The same caller with a generic callee returning a clone: same verdict.
// callee: begin
fn pick<T: Clone>(a: List<T>) -> lends T = a[0].clone()
// callee: end
var xs = [[1]]
let r = pick(xs)
xs.push([2]) // <- here
print(r.len)
