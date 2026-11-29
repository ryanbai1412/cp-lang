// expect: E0603
// rule: 05.5.1
// engines: next
// A tuple built from a lent parameter is built from one, so returning it needs `lends` or a
// `.clone()` (R5).
fn f(q: List<Int>) -> (List<Int>, List<Int>):
    let one: List<Int> = [1]
    let step = (one, q)
    step // <- here
print(f([5]))
