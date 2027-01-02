// expect: ok, output "8"
// rule: 05.4.5
fn change(x: ?mut Int = None) -> (Int -> Int):
    if let a = x:
        a += 2
    return n => n + 3
var v = 3
let f = change(mut v)
print(f(v))
