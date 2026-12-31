// expect: E0601
// rule: 07.5.9
domain V = 1..=4
fn paint(mut x: IndexedMut<V, Int>, mut y: IndexedMut<V, Int>):
    x.fill(1)
    y.fill(2)
var a = [V] v => 0
paint(mut a[..V(3).r], mut a[V(2).l..]) // <- here
