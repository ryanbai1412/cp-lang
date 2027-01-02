// expect: ok, output "5 8 12 20"
// rule: 05.4.5
fn four(a: ?mut Int = None, b: ?mut Int = None, c: ?mut Int = None, d: ?mut Int = None):
    if let x = a:
        x += 2
    if let x = d:
        x += 3
fn five(a: ?mut Int = None, b: ?mut Int = None, c: ?mut Int = None, d: ?mut Int = None, e: ?mut Int = None):
    if let x = b:
        x += 5
    if let x = e:
        x *= 2
var first = 3
var second = 5
var third = 7
var fourth = 10
four()
four(mut first, d: mut second)
five()
five(b: mut third, e: mut fourth)
print(first, second, third, fourth)
