// expect: ok, output "1 10 3 4 5"
// rule: 05.8.1 05.8.2
struct Bag:
    var items: List<Int>
    var other: List<Int>
fn update(mut xs: IndexedMut<Int, Int>, mut ys: List<Int>):
    ys.push(5)
    xs[1] = 10
var b = Bag([1, 2, 3], [4])
update(mut b.items[0..2], mut b.other)
print(b.items, b.other)
