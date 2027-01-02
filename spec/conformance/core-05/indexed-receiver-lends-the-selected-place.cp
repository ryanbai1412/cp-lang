// expect: ok, output "2\n2\n3\n1 6 3 4 5 4"
// rule: 05.6.5 05.8.2
struct Rows:
    var xs: List<List<Int>>
    fn last(self, n: Int = 0, bias: Int = 0) -> lends List<Int> = xs[n + bias]
    fn last(mut self, n: Int = 1, bias: Int = 0) -> lends mut List<Int> = xs[n + bias]
var r = [Rows([[1], [2]])]
var count = 0
fn index() -> Int:
    count += 1
    0
fn key() -> Int:
    print(count)
    1
fn bump(mut x: List<Int>, v: Int):
    x.push(v)
r[index()].last().push(3)
bump(mut r[index()].last(n: key()), key() + 3)
r[index()].last(bias: 0, n: key()).push(5)
r[index()].last()[0] += 4
print(r[0].last(), r[0].xs[1], count)
