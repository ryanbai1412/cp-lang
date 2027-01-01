// expect: ok, output "2\n1 7 8 2\n1 7 8 2\n7 8 9"
// rule: 06.3.1 06.3.2
// Evaluate fresh arguments at construction and lend the list until the last walk.
fn next(mut n: Int) -> List<Int>:
    n += 1
    [n]
var n = 0
var xs = [7, 8]
let g = chain(next(mut n), xs, next(mut n))
print(n)
print(g)
print(g)
xs.push(9)
print(xs)
