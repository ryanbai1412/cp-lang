// expect: E0606
// rule: 08.1.2
// `Items<S>` needs `S: Indexed<D, T>` to fix its `D` and `T`; a parameter bounded only by
// `Seq<T>` has no keys for `.items.rev` to read.
fn walk<S: Seq<T>, T: Show>(s: S):
    for p in s.items.rev:
        print(p)
walk([4, 5, 6])
