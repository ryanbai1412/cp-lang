// expect: ok, output "4 5 2"
// engines: next
// A piece's place in the walk by length, then left end; a range coerces to a piece.
domain V = 0..3
fn ord_of(p: Piece<V>) -> Int = p.ord
print(ord_of(V(1)..=V(2)), ord_of(V(0)..=V(2)), ord_of(V(2)..=V(2)))
