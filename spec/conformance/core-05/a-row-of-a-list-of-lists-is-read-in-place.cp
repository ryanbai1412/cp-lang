// expect: ok, output "5\n9 7 1 3 2\n4"
// rule: 05.3.6
// `a[1]` binds a read lend of `a`, and `a[0][1]` reads its row in place: neither copies the
// row. Once the lends end `a` is written, and the `.clone()` bound to `b` is its own.
fn count(g: List<List<Int>>) -> Int:
    var c = 0
    for p in 0..g.len:
        for j in 0..g[p].len:
            if g[p][j] % 2 == 0: c += 1
    c
var a = [[1, 2], [3, 4]]
var b = a[0].clone()
let r = a[1]
print(r[0] + a[0][1])
a[0][0] = 9
a[1] = [7, 8]
b.push(5)
print(a[0][0], a[1][0], b[0], b.len, a[0].len)
a.push([6, 10])
print(count(a))
