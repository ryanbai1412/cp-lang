// expect: ok, output "5 20 21 22\n1"
// rule: 04b.1.5
// The range argument is a call: it runs once, and the table covers its keys.
var calls = 0
fn from(n: Int) -> Range<Int>:
    calls += 1
    n..n + 3
let a = [4, 5, 6].rekey(from(20))
print(a[21], a.keys)
print(calls)
