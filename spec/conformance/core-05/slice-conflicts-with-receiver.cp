// expect: E0601
// rule: 05.8.1 05.8.2
struct Bag:
    var items: List<Int>

    fn update(mut self, mut xs: IndexedMut<Int, Int>):
        self.items.push(0)
        xs[1] = 10

var b = Bag([1, 2, 3])
b.update(mut b.items[0..2]) // <- here
