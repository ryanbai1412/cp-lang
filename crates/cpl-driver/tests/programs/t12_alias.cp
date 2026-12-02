// expect: E0602
// rule: 05.11.1
// The call reads the passed place through its parameter and its fn writes that place (R10):
// two accesses, one a write, so it is E0602 (decision 783); a `.clone()` argument passes.
// input: "\n"
var log: List<Int> = [1, 2, 3]
fn total(xs: List<Int>) -> Int:
    var s = 0
    for i in 0..xs.len:
        if log.len < 2000: log.push(xs[i])
        s += xs[i]
    s
print("{total(log)} {log.len}") // <- here
