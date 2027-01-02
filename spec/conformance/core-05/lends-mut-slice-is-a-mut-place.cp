// expect: ok, output "5 6 7 8 9\n6 5 9 8 7\n9 5 6 7 8"
// rule: 05.1.1
// rule: 05.6.3
// A `lends mut` slice is a place like any other: a generic fn that changes its `mut` argument, or a method that changes its receiver, writes through it into the source.
domain V = 0..5
struct Bag:
    cnt: [V]Int
    xs: List<Int>

    fn window(mut self, l: V, r: V) -> lends mut Slice<[V]Int>:
        lend mut cnt[l..=r]

    fn part(mut self, l: Int, r: Int) -> lends mut Slice<List<Int>>:
        lend mut xs[l..r]

fn flip<S: IndexedMut<K, T>, K: Domain, T>(mut s: S) = s.reverse()
var b = Bag([V] v => 9 - Int(v), [9, 8, 7, 6, 5])
b.window(V(0), V(4)).sort()
print(b.cnt)
flip(mut b.part(1, 5))
b.part(1, 5).sort()
reverse(mut b.window(V(1), V(4)))
reverse(mut b.window(V(0), V(4)))
reverse(mut b.window(V(1), V(4)))
print(b.cnt)
print(b.xs)
