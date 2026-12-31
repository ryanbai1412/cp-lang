// expect: ok, output "1 20 30 4"
// rule: 07.5.11
domain V = 1..=4
fn scale(mut a: IndexedMut<V, Int>):
    for v in a.keys: a[v] *= 10
var a = [V] v => Int(v)
scale(mut a[V(2)..V(4)])
print(a)
