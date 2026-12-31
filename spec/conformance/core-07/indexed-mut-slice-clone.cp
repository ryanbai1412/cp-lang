// expect: ok, output "1 12 13 4 1 2 3 4"
// rule: 07.5.11
fn bump(mut a: IndexedMut<Int, Int>):
    for i in a.keys: a[i] += 10
var a = [1, 2, 3, 4]
let b = a.clone()
bump(mut a[1..3])
bump(mut a[2..2])
print(a, b)
