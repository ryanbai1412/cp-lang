// expect: ok, output "132"
// rule: 05.3.5 05.3.6
// input: "8\n"
// Project through a field on either side of a getter, then consume the
// list with one scalar read or an early return from a walk.
struct Bundle:
    data: List<Int>
    fn values(self) -> lends List<Int> = data

struct Owner:
    inner: Bundle
    fn values(self) -> lends List<Int> = inner.data

struct Table:
    var rows: List<List<Int>>

let n = read<Int>()
let source = Owner(inner: Bundle(data: List(1..=n)))
fn size() -> Int = source.values().len
fn at(i: Int) -> Int = source.inner.values()[i]
fn head(s: Owner) -> Int:
    for x in s.inner.values(): return x
    0

var total = 0
for i in 0..n:
    total += at(i) + size() + head(source)

// The row can change between walks, but stays put during each walk.
var table = Table(rows: [])
table.rows.push([])
for start in 1..=2:
    table.rows[0] = List(start..n + start)
    for _ in 0..n:
        for x in table.rows[0]:
            total += x
            break
print(total)
