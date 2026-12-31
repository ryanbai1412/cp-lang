// expect: E0601
// rule: 05.8.2
domain V = 1..=4
fn paint(mut x: IndexedMut<V, Int>, mut y: IndexedMut<V, Int>):
    for k in x.keys: x[k] = 1
    for k in y.keys: y[k] = 2
var a = [V] v => 0
let c = V(3).l
paint(mut a[..c], mut a[V(2).l..]) // <- here
print(a[V(2)])
