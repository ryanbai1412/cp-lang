// expect: ok, output "4 YES NO\n2"
// rule: 08.1.6
// rule: 06.4.14
// An enum with payloads and a struct are `Hash` from their parts: an enum by its variant and
// payload, so values differing only in payload are different keys.
enum Cell:
    At(r: Int, c: Int)
    Named(s: Str)
    Gone
struct P(a: Int, b: Str)
var s: HashSet<Cell> = HashSet()
for x in [Cell.At(1, 2), Cell.At(2, 1), Cell.At(1, 2), Cell.Named("a"), Cell.Gone, Cell.Gone]:
    s.insert(x.clone())
print(s.len, yes(Cell.At(2, 1) in s), yes(Cell.At(3, 3) in s))
var m: HashMap<P, Int> = HashMap()
m[P(1, "x")] = 1
m[P(1, "y")] = 2
m[P(1, "x")] = 3
print(m.len)
