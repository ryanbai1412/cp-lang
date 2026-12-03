// expect: ok, output "0 2\n4"
// input: "3\n"
// rule: 11.3.1
// A program's top-level `domain Cut` shares its name with std's `Cut`, but std's own bodies,
// such as `Range.start` and a `SegTree` fold, still mean std's: library code never sees the
// program's names.
let n: 1..=10 = read()
domain Cut = 0..=n
let r = Cut(1)..=Cut(2)
print(Int(r.start.l!), r.len)
var st = SegTree<Cut, Int>(Monoid<Int>(0, (a, b) => a + b))
st.set(Cut(1), 4)
print(st.fold(Cut(1)..=Cut(2)))
