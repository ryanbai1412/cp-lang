// expect: E0606
// rule: R08.1.1
// An impl's associated type agrees with the impl of its supertrait for the same type (decision
// 813): `impl Keyed` choosing `Hit = Entry<Int, Int>` needs `impl Seq`'s `Hit` to be it, or a
// search would answer a plain `Int` where `.key` is promised.
struct Bag:
    xs: List<Int>
impl Seq<Int> for Bag:
    fn iter(self) -> yields lends Int:
        for x in self.xs: yield x
impl Keyed<Int, Int> for Bag: // <- here
    type Hit = Entry<Int, Int>
    fn items(self) -> yields lends(self) (Int, Int):
        for i in 0..self.xs.len: yield (i, self.xs[i])
print(Bag(xs: [1]).first!)
