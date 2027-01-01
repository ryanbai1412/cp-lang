// expect: ok, output "1 9 1\n7 0"
// rule: 01.6.4
fn key(mut calls: Int) -> Int:
    calls += 1
    calls
var calls = 0
var c: Counter<Int> = Counter(init: 7)
c[key(mut calls)] += 2
print(calls, c[1], c.len)
c[1] = 7
print(c[1], c.len)
