// expect: E0602
// rule: 05.9.1
// The same caller with a callee whose body returns a fresh list: same verdict.
// callee: begin
fn get(a: List<List<Int>>) -> lends List<Int> = [a.len]
// callee: end
var xs = [[1]]
let r = get(xs)
xs.push([2]) // <- here
print(r.len)
