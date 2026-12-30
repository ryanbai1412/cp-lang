// expect: ok, output "3"
// rule: 05.10.1
// Two sibling nested fns call each other; the one that reads the outer `v` only through its
// position, `v.ord`, still captures `v`, and the group's capture set holds it for both.
fn ends<D: Domain>(v: D) -> Int:
    fn a(k: Int) -> Int = if k == 0: v.ord else: b(k - 1)
    fn b(k: Int) -> Int = a(k)
    a(2)
domain V = 0..5
print(ends(V(3)))
