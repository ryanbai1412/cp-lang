// expect: ok, output "2 1 2 48"
// input: "4\n"
// rule: 06.3.1 06.3.2
// Evaluate fresh arguments in order, once, even across repeated walks.
let n: 1..=10000 = read()
var calls = 0
fn next() -> List<Int>:
    calls += 1
    [calls for _ in 0..n]
let walk = chain(next(), next())
let before = calls
var total = 0
for k in 0..n:
    total += walk.sum()
print(before, walk.first!, calls, total)
