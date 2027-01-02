// expect: ok, output "10 5\n10 8\n8 10"
// rule: 05.8.2
var xs = [7, 5]
var i = 0
fn arg() -> Int:
    i = 1
    3
fn bump(mut x: Int, n: Int):
    x += n
bump(mut xs[i], arg())
print(xs)
i = 0
bump(n: arg(), x: mut xs[i])
print(xs)
var j = 0
if i != j:
    swap(mut xs[i], mut xs[j])
print(xs)
