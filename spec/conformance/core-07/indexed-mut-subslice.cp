// expect: ok, output "1 2 13 4"
// rule: 07.5.11
fn bump(mut xs: IndexedMut<Int, Int>):
    for i in xs.keys: xs[i] += 10
var a = [1, 2, 3, 4]
bump(mut a[1..4][2..3])
print(a)
