// expect: E0602
// rule: 05.11.1
// The call reads the passed place through its parameter and its fn writes that place (R10):
// two accesses, one a write, so it is E0602 (decision 783); a `.clone()` argument passes.
var g = [1, 2, 3, 4]
fn grow():
    g.push(5)
fn f(a: List<Int>) -> Int:
    grow()
    a[0] * 1
print(f(g), g.len) // <- here
