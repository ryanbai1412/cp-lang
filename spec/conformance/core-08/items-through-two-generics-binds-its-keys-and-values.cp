// expect: ok, output "1 5\n2 6\n2 6\n1 5\n0 4"
// rule: 08.1.2
// The bound's `D` and `T` pass on through a second generic fn the same way.
fn walk<S: Indexed<D, T>, D: Show, T: Show>(s: S):
    for (k, x) in s.items.drop(1):
        print(k, x)
    for (k, x) in s.items.rev:
        print(k, x)
fn outer<S: Indexed<D, T>, D: Show, T: Show>(s: S) = walk(s)
outer([4, 5, 6])
