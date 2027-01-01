// expect: ok, output "15"
// rule: 09.5.4
fn increase(mut x: Int, by: Int) = @cpp("x += by;")
var n = 12
increase(mut n, 3)
print(n)
