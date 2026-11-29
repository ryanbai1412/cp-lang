// expect: ok, output "3"
// rule: 02.9.7
// A fn whose result leaves a `_` recurses through a helper whose result is written out, and
// declares the domain itself.
struct S<V, P>:
    at: [P]V
fn depth(k: Int) -> Int:
    if k > 3:
        return depth(k - 1)
    k
fn mk(k: Int) -> S<Int, _>:
    domain P = 0..depth(k)
    S<Int, P>([P] _ => 7)
print(mk(5).at.len)
