// expect: ok, output "1 5\n2 6\n2 6\n1 5\n0 4"
// rule: 08.1.2
// At a type parameter `S: Indexed<D, T>`, `Items<S>`'s `D` and `T` are the parameter's own
// bound's `D` and `T`, so `.items.drop(1)` and `.items.rev` read them in a generic fn too.
fn walk<S: Indexed<D, T>, D: Show, T: Show>(s: S):
    for (k, x) in s.items.drop(1):
        print(k, x)
    for (k, x) in s.items.rev:
        print(k, x)
walk([4, 5, 6])
