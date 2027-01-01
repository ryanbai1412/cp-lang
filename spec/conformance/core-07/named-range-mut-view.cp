// expect: ok, output "5 12 13 14 1"
// rule: 07.1.5 07.5.11
fn bump(mut xs: IndexedMut<Int, Int>):
    for i in xs.keys: xs[i] += 10
var a = [5, 4, 3, 2, 1]
let middle = 1..4
a[middle].sort()
bump(mut a[middle])
print(a)
