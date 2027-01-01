// expect: ok, output "3 5 7"
// rule: 05.9.2
// The consumer replaces the global while the producer is suspended.
var xs = [1, 2, 3, 4]
fn pairs() -> yields Int:
    for (a, b) in xs.adjacent: yield a + b
var sums: List<Int> = []
for x in pairs():
    xs = [10]
    sums.push(x)
print(sums)
