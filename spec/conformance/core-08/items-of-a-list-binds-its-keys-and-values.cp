// expect: ok, output "1 5\n2 6\n2 6\n1 5\n0 4"
// rule: 08.1.2
// `Items<S: Indexed<D, T>>` names `D` and `T` only in its bound, so the impl a list takes for
// `Indexed` fixes them: `.items.drop(1)` and `.items.rev` read the list's keys and values.
for (k, x) in [4, 5, 6].items.drop(1):
    print(k, x)
for (k, x) in [4, 5, 6].items.rev:
    print(k, x)
