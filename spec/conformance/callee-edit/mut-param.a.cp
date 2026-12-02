// expect: E0602
// rule: 05.9.1
// The callee writes through its `mut` param.
// callee: begin
fn touch(mut a: List<List<Int>>):
    a.push([3])
// callee: end
var xs = [[1]]
let r = xs[0]
touch(mut xs) // <- here
print(r.len)
