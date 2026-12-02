// expect: E0602
// rule: 05.9.1
// The callee's body returns a lend; the caller sees only its `lends` result.
// callee: begin
fn get(a: List<List<Int>>) -> lends List<Int> = a[0]
// callee: end
var xs = [[1]]
let r = get(xs)
xs.push([2]) // <- here
print(r.len)
