// expect: ok, output "3 1\n1"
// A field of a lent parameter is lent too (R05.3.6); `.clone()` is the copy written to, and `m.xs` reads unchanged afterwards.
struct S:
    xs: List<Int>
    n: Int
fn run(m: S) -> Int:
    var acc = m.xs.clone()
    acc.push(m.n)
    print(acc.len, m.n)
    m.xs.len
print(run(S([4, 5], 1)) - 1)
