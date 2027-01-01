// expect: E0601
// rule: 04b.1.12 05.8.2
// Unequal positions on different axes still meet at (i, j).
domain V = 0..3
var g: [V, V]Int = 0
let i = V.first!
let j = V.last!
fn clear<A: IndexedMut<V, Int>, B: IndexedMut<V, Int>>(mut a: A, mut b: B):
    a[V.first!] = 0
    b[V.last!] = 0
if i != j:
    clear(mut g.rows[i], mut g.cols[j]) // <- here
