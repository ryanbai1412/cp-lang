// expect: E0601
// rule: 05.10.3 05.11.1
// has: "also accesses it by name"
// lacks: "closure"
var xs = [1]
fn current() -> Int = xs.len
fn grow(mut dst: List<Int>):
    dst.push(current())
grow(mut xs) // <- here
