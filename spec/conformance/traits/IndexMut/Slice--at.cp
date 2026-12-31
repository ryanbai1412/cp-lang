// expect: ok, output "1 7 3"
// engines: next
fn set(mut s: IndexedMut<Int, Int>):
    s[1] = 7
var a = [1, 2, 3]
set(mut a[1..3])
print(a)
