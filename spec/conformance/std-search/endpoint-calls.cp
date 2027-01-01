// expect: ok, output "30 9"
// rule: 09.2.3
// input: "3\n"
// On two elements a cut at 0 probes 1, 0, then 1. A cut at 2 probes 1, then 0.
// Even a release build must run the predicate at the opposite end.
var calls = 0
fn yes(i: Int) -> Bool:
    calls += 1
    true
fn no(i: Int) -> Bool:
    calls += 1
    false

let n = read<Int>()
let r = 0..2
var sum = 0
for i in 0..n:
    sum += r.first_true(yes)!
    sum += r.last_true(no) ?? -1
    sum += r.bsearch(no).ord
    sum += r.bsearch(yes, last: true).ord
print(calls, sum)
