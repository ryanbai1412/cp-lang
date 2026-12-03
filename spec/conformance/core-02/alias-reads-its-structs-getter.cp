// expect: ok, output "0 3 1"
// rule: 02.6.2
// A type alias is the type it names everywhere, so `T.empty` and `T.full` read `Subset<W>`'s
// self-less `@get` fns over a fieldless enum, as `Subset<W>.empty` does.
enum W = A | B | C
type T = Subset<W>
let s = T.empty.with(W.B)
print(T.empty.len, T.full.len, s.len)
