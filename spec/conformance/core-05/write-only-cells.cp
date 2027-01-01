// expect: ok, output "4 10 1 4 3"
// input: "4\n"
let n: 2..=10000 = read()
domain V = 0..n
struct Mark:
    key: Int
    value: Int
var calls = 0
var total = 0
fn mark(i: Int) -> Mark:
    calls += 1
    total += i
    Mark(i, total)
var unused: [V]Mark = Mark(0, 0)
var seen: [V](Int, Int) = (0, 0)
var other: [V](Int, Int) = (0, 0)
var counts: [V]?Int = None
for v in V:
    unused[v] = mark(v.ord + 1)
    seen[v] = (v.ord + 1, 0)
    other[v] = (0, v.ord)
    counts[v] = v.ord
let first = V(0)
let last = V(n - 1)
let cell = mut counts[first]
cell = cell! + 3
print(calls, total, seen[first].0, seen[last].0, cell!)
