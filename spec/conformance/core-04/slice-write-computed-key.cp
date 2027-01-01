// expect: ok, output "4 2 3\n4 2 3"
// rule: 07.4.2
var a = [4, 1, 3]
a[a.argmin()!] += 1
print(a)
fn bump() -> List<Int>:
    var b = [4, 1, 3]
    b[b.argmin()!] += 1
    b
print(bump())
