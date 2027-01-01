// expect: ok, output "5 1 11\n7 4 47"
// rule: 07.9.11
var calls = 0
fn visit(x: Int) -> Int:
    calls += 1
    10 * x + calls

let xs = (1..=5).map(visit)
let first = xs.min()!
print(calls, first.key, first.val)
let last = xs.rev.find(x => x < 50)!
print(calls, last.key, last.val)
