// expect: ok, output "7 7\n4 4\n9 6"
// rule: R01.6.4 R07.9.11
var a = [3, 7]
a[0] = a.last!
print(a[0], a[1])
fn overwrite():
    var b = [4, 8]
    let first = b.first!
    b[1] = first
    print(b[0], b[1])
overwrite()
var c = [3, 6]
c[0] += c.last!
print(c[0], c[1])
