// expect: ok, output "YES 2 3 YES"
// rule: 02.6.2
// input: "1 0 3 4 2\n"
// `Perm<V>` is a struct: `gen<[V]E>()` draws each element by `E`, never by Perm's impl, and a read `Perm` indexes, inverts and walks.
domain V = 0..5
type Zero = 0..=0
let zeros = gen<[V]Zero>()
let p: Perm<V> = read()
let q = p.inverse()
print(yes(V.all(v => q[p[v]] == v)), p.cycles().len, Functional(p).cycle_len(V(2)), yes(V.all(v => zeros[v] == 0)))
