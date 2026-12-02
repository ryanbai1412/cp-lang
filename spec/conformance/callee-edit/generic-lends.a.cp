// expect: E0602
// rule: 05.9.1
// A generic callee whose body returns a lend of an element.
// callee: begin
fn pick<T: Clone>(a: List<T>) -> lends T = a[0]
// callee: end
var xs = [[1]]
let r = pick(xs)
xs.push([2]) // <- here
print(r.len)
