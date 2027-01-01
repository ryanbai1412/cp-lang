// expect: E0305
// has: "`Counts` is not indexed"
struct Counts:
    p: List<Int>

    fn at(self, i: Int) -> Int = self.p[i]
    fn cut(self, k: Int) -> Int = self.p[k]

let t = Counts([0, 3, 4])
print(t[1]) // <- here
