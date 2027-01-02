// expect: ok, output "2\n3\n4\n5\n9\n3\n4\n7"
// rule: 05.8.2 01.6.4
var i = 2
var xs = [1]
fn key() -> Int:
    i = 1
    0
xs[key()] = i
print(xs)
var rows = [[2]]
fn rhs() -> Int:
    print(3)
    7
fn row() -> Int:
    print(4)
    0
fn col() -> Int:
    print(5)
    0
rows[row()][col()] += rhs()
print(rows[0])
fn values() -> List<Int>:
    [rhs()]
xs[row()..1] = values()
print(xs)
