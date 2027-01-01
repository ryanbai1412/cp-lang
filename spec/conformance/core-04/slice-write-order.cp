// expect: ok, output "9 5 4 8 7\n2"
// rule: 04b.1.3 07.4.2
var calls = 0
fn lo() -> Int:
    calls += 1
    1
var a = [9, 0, 0, 8, 7]
let b = [2, 3, 4, 5]
a[lo()..3] = b[2..].rev
a[lo()..1] = []
print(a)
print(calls)
