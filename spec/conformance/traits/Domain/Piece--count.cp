// expect: ok, output "6 1"
// engines: next
// `D.ranges` holds every non-empty range: `n(n + 1) / 2` of them.
domain V = 0..3
domain W = 0..1
print(Piece<V>.count, Piece<W>.count)
