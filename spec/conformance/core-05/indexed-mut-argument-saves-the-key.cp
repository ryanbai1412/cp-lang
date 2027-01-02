// expect: ok, output "10 5\n10 8\n8 10\n10 8\n13 8"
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
fn cell(mut xs: List<Int>, k: Int) -> lends mut Int = xs[k]
if i != j:
    swap(mut cell(mut xs, i), mut cell(mut xs, j))
print(xs)
i = 0
bump(mut cell(mut xs, i), arg())
print(xs)
