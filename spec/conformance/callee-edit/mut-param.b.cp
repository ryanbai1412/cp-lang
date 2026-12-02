// expect: E0602
// rule: 05.9.1
// The same caller with a callee that only reads its `mut` param: same verdict.
// callee: begin
fn touch(mut a: List<List<Int>>):
    print(a.len)
// callee: end
var xs = [[1]]
let r = xs[0]
touch(mut xs) // <- here
print(r.len)
