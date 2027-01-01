// expect: ok, output "0 3\n1"
// rule: 06.4.1
var calls = 0
fn limit() -> 1..=9:
    calls += 1
    3
fn size(n: 1..=9, a: List<1..n + 1>) -> Int = a.len
print(size(2, []), size(limit(), [1, 2, 3]))
print(calls)
