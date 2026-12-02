// expect: ok, output "1"
// rule: 05.9.1
// The same caller with a callee building its result another way: same verdict.
// callee: begin
fn make(a: List<List<Int>>) -> List<Int> = [a.len]
// callee: end
var xs = [[1]]
let r = make(xs)
xs.push([2])
print(r.len)
