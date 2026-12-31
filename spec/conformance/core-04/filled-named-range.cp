// expect: ok, output "3 8 5"
// rule: 04b.1.5
fn f(start: Int, n: Int):
    let r = start..start + n
    var a = [r]5
    a[start] += 3
    print(a.len, a[start], a[start + 2])
f(1000000000, 3)
